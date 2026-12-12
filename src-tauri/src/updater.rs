//! 应用内更新器:检测 GitHub Release、优先经活跃代理流式下载、SHA-256 校验与拉起安装。

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use reqwest::header::USER_AGENT;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;

use crate::error::{AppError, CmdResult};
use crate::process::manager::ListenEndpoint;
use crate::process::Manager as RuntimeManager;

const RELEASE_API_URL: &str = "https://api.github.com/repos/iamlinhui/naive-gui/releases/latest";
const RELEASE_URL_PREFIX: &str = "https://github.com/iamlinhui/naive-gui/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AssetKind {
    WindowsInstaller,
    WindowsPortable,
    MacosDmg,
    MacosPortable,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchedAsset {
    pub name: String,
    pub download_url: String,
    pub size: Option<u64>,
    pub kind: AssetKind,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub notes: String,
    pub published_at: Option<String>,
    pub asset: Option<MatchedAsset>,
    pub checksum_url: Option<String>,
    pub via_proxy: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<u8>,
    pub stage: &'static str,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub file_path: String,
    pub file_name: String,
    pub sha256: String,
    pub verified: bool,
    pub kind: AssetKind,
}

#[derive(Debug, serde::Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
}

#[derive(Debug, serde::Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

pub struct UpdateManager {
    downloading: AtomicBool,
    cancel: AtomicBool,
    last_downloaded: Mutex<Option<PathBuf>>,
}

impl Default for UpdateManager {
    fn default() -> Self {
        Self {
            downloading: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            last_downloaded: Mutex::new(None),
        }
    }
}

struct DownloadFlagGuard<'a>(&'a AtomicBool);
impl Drop for DownloadFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn strip_v_and_split(v: &str) -> ((u64, u64, u64), Option<&str>) {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match clean.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (clean, None),
    };
    let mut nums = core.split('.').map(|s| s.parse::<u64>().unwrap_or(0));
    let major = nums.next().unwrap_or(0);
    let minor = nums.next().unwrap_or(0);
    let patch = nums.next().unwrap_or(0);
    ((major, minor, patch), pre)
}

/// 语义化版本比较:去除前导 v,同版本号时正式版高于预发布版
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (c_core, c_pre) = strip_v_and_split(current);
    let (l_core, l_pre) = strip_v_and_split(latest);
    if l_core != c_core {
        return l_core > c_core;
    }
    match (c_pre, l_pre) {
        (Some(_), None) => true,
        (Some(cp), Some(lp)) => lp > cp,
        _ => false,
    }
}

/// 根据平台、架构与安装形态确定期望的 Release 资产后缀
pub fn expected_asset_suffix(os: &str, arch: &str, is_installed: bool) -> (&'static str, AssetKind) {
    match (os, arch, is_installed) {
        ("windows", _, true) => ("-windows-setup.exe", AssetKind::WindowsInstaller),
        ("windows", _, false) => ("-windows-portable.zip", AssetKind::WindowsPortable),
        ("macos", "aarch64", true) => ("-macos-arm64.dmg", AssetKind::MacosDmg),
        ("macos", "aarch64", false) => ("-macos-arm64-portable.zip", AssetKind::MacosPortable),
        ("macos", _, true) => ("-macos-x64.dmg", AssetKind::MacosDmg),
        ("macos", _, false) => ("-macos-x64-portable.zip", AssetKind::MacosPortable),
        _ => ("-windows-portable.zip", AssetKind::WindowsPortable),
    }
}

fn detect_asset_kind() -> (&'static str, AssetKind) {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let is_installed = if os == "windows" {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("uninstall.exe").exists()))
            .unwrap_or(false)
    } else if os == "macos" {
        std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().starts_with("/Applications/"))
            .unwrap_or(false)
    } else {
        false
    };
    expected_asset_suffix(os, arch, is_installed)
}

pub fn validate_release_url(url: &str) -> CmdResult<()> {
    let u = url.trim();
    if !u.starts_with(RELEASE_URL_PREFIX) || u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::Bad(format!("不允许的更新链接: {url}")));
    }
    Ok(())
}

pub fn validate_file_name(name: &str) -> CmdResult<()> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains('\0')
    {
        return Err(AppError::Bad(format!("非法文件名: {name}")));
    }
    Ok(())
}

/// 从 sha256sum 格式文本中提取指定文件的 64 位小写 hex 摘要
pub fn parse_checksum_for(content: &str, file_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name_raw) = parts.next() else {
            continue;
        };
        let clean_name = name_raw.trim_start_matches('*');
        let base_name = clean_name.rsplit(['/', '\\']).next().unwrap_or(clean_name);
        if base_name == file_name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn user_agent() -> String {
    format!("NaiveGUI/{}", current_version())
}

/// 优先构造走本地运行中代理的客户端,失败后自动回退直连
fn build_clients(active_listen: &[ListenEndpoint], for_download: bool) -> Vec<(reqwest::Client, bool)> {
    let mut out = Vec::new();
    let proxy_ep = active_listen
        .iter()
        .find(|l| l.proto == "socks")
        .or_else(|| active_listen.iter().find(|l| l.proto == "http"));

    let make_builder = || {
        let b = reqwest::Client::builder().danger_accept_invalid_certs(false);
        if for_download {
            b.connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(30))
        } else {
            b.timeout(Duration::from_secs(15))
        }
    };

    if let Some(ep) = proxy_ep {
        if let Ok(proxy_url) = crate::nettest::build_proxy_url(ep) {
            if let Ok(proxy) = reqwest::Proxy::all(&proxy_url) {
                if let Ok(client) = make_builder().proxy(proxy).build() {
                    out.push((client, true));
                }
            }
        }
    }

    if let Ok(direct) = make_builder().build() {
        out.push((direct, false));
    }
    out
}

async fn get_text_with_fallback(
    url: &str,
    active_listen: &[ListenEndpoint],
) -> CmdResult<(String, bool)> {
    let clients = build_clients(active_listen, false);
    let mut last_err = String::from("无法初始化 HTTP 客户端");
    for (client, via_proxy) in clients {
        let resp = client
            .get(url)
            .header(USER_AGENT, user_agent())
            .header("Accept", "application/vnd.github+json")
            .send()
            .await;
        match resp {
            Ok(r) if r.status().is_success() => {
                let text = r.text().await.map_err(|e| AppError::Bad(e.to_string()))?;
                return Ok((text, via_proxy));
            }
            Ok(r) => {
                last_err = format!("HTTP {}", r.status());
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }
    Err(AppError::Bad(format!("请求更新信息失败: {last_err}")))
}

pub async fn check_update(runtime: &RuntimeManager) -> CmdResult<UpdateInfo> {
    let active_listen = runtime.active_listen().await;
    let (body, via_proxy) = get_text_with_fallback(RELEASE_API_URL, &active_listen).await?;
    let rel: GithubRelease =
        serde_json::from_str(&body).map_err(|e| AppError::Bad(format!("解析版本信息失败: {e}")))?;

    let latest_clean = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let cur = current_version().to_string();
    let has_update = is_newer_version(&cur, &latest_clean);

    let (suffix, kind) = detect_asset_kind();
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.ends_with(suffix) && validate_release_url(&a.browser_download_url).is_ok())
        .map(|a| MatchedAsset {
            name: a.name.clone(),
            download_url: a.browser_download_url.clone(),
            size: a.size,
            kind,
        });

    let checksum_url = rel
        .assets
        .iter()
        .find(|a| a.name == "checksums.txt" && validate_release_url(&a.browser_download_url).is_ok())
        .map(|a| a.browser_download_url.clone());

    let release_url = if validate_release_url(&rel.html_url).is_ok() {
        rel.html_url
    } else {
        format!("{RELEASE_URL_PREFIX}releases")
    };

    Ok(UpdateInfo {
        current_version: cur,
        latest_version: latest_clean,
        has_update,
        release_url,
        notes: rel.body.unwrap_or_default().trim().to_string(),
        published_at: rel.published_at,
        asset,
        checksum_url,
        via_proxy,
    })
}

impl UpdateManager {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub async fn download(
        &self,
        app: &AppHandle,
        runtime: &RuntimeManager,
        url: String,
        file_name: String,
        kind: AssetKind,
        checksum_url: Option<String>,
    ) -> CmdResult<DownloadResult> {
        validate_release_url(&url)?;
        validate_file_name(&file_name)?;
        if let Some(cu) = checksum_url.as_deref() {
            validate_release_url(cu)?;
        }

        if self
            .downloading
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(AppError::Bad("已有更新正在下载中".into()));
        }
        let _guard = DownloadFlagGuard(&self.downloading);
        self.cancel.store(false, Ordering::SeqCst);

        let dl_dir = app
            .path()
            .download_dir()
            .unwrap_or_else(|_| std::env::temp_dir());
        std::fs::create_dir_all(&dl_dir)?;
        let part_path = dl_dir.join(format!("{file_name}.part"));
        let final_path = dl_dir.join(&file_name);

        let active_listen = runtime.active_listen().await;
        let clients = build_clients(&active_listen, true);

        let mut resp_opt = None;
        let mut last_err = String::from("无法建立连接");
        for (client, _) in clients {
            match client
                .get(&url)
                .header(USER_AGENT, user_agent())
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    resp_opt = Some(r);
                    break;
                }
                Ok(r) => {
                    last_err = format!("HTTP {}", r.status());
                }
                Err(e) => {
                    last_err = e.to_string();
                }
            }
        }
        let mut resp =
            resp_opt.ok_or_else(|| AppError::Bad(format!("下载安装包失败: {last_err}")))?;

        let total = resp.content_length();
        let file = std::fs::File::create(&part_path)?;
        let mut writer = std::io::BufWriter::new(file);
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut last_emit = Instant::now() - Duration::from_secs(1);

        loop {
            if self.cancel.load(Ordering::SeqCst) {
                drop(writer);
                let _ = std::fs::remove_file(&part_path);
                return Err(AppError::Bad("已取消下载".into()));
            }
            let chunk = match resp.chunk().await {
                Ok(Some(c)) => c,
                Ok(None) => break,
                Err(e) => {
                    drop(writer);
                    let _ = std::fs::remove_file(&part_path);
                    return Err(AppError::Bad(format!("下载中断: {e}")));
                }
            };
            writer.write_all(&chunk)?;
            hasher.update(&chunk);
            downloaded += chunk.len() as u64;

            if last_emit.elapsed() >= Duration::from_millis(80) {
                let percent = total
                    .filter(|t| *t > 0)
                    .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8);
                let _ = app.emit(
                    "update:progress",
                    DownloadProgress {
                        downloaded,
                        total,
                        percent,
                        stage: "downloading",
                    },
                );
                last_emit = Instant::now();
            }
        }

        if self.cancel.load(Ordering::SeqCst) {
            drop(writer);
            let _ = std::fs::remove_file(&part_path);
            return Err(AppError::Bad("已取消下载".into()));
        }

        writer.flush()?;
        let raw_file = writer
            .into_inner()
            .map_err(|e| AppError::Io(e.into_error()))?;
        raw_file.sync_all()?;
        drop(raw_file);

        let _ = app.emit(
            "update:progress",
            DownloadProgress {
                downloaded,
                total,
                percent: Some(100),
                stage: "verifying",
            },
        );

        let actual_sha256 = hasher.finalize_hex();
        let mut verified = false;

        if let Some(cu) = checksum_url {
            if let Ok((txt, _)) = get_text_with_fallback(&cu, &active_listen).await {
                if let Some(expected) = parse_checksum_for(&txt, &file_name) {
                    if expected != actual_sha256 {
                        let _ = std::fs::remove_file(&part_path);
                        return Err(AppError::Bad(
                            "安装包 SHA-256 校验未通过,文件可能已损坏,请重新下载".into(),
                        ));
                    }
                    verified = true;
                }
            }
        }

        if let Some(t) = total {
            if downloaded != t {
                let _ = std::fs::remove_file(&part_path);
                return Err(AppError::Bad("安装包下载不完整,请重试".into()));
            }
        }

        if final_path.exists() {
            let _ = std::fs::remove_file(&final_path);
        }
        std::fs::rename(&part_path, &final_path)?;

        *self.last_downloaded.lock().await = Some(final_path.clone());

        Ok(DownloadResult {
            file_path: final_path.to_string_lossy().into_owned(),
            file_name,
            sha256: actual_sha256,
            verified,
            kind,
        })
    }

    pub async fn install(
        &self,
        app: &AppHandle,
        runtime: &RuntimeManager,
        file_path: String,
        kind: AssetKind,
    ) -> CmdResult<()> {
        let allowed = self
            .last_downloaded
            .lock()
            .await
            .clone()
            .ok_or_else(|| AppError::Bad("尚未下载更新安装包".into()))?;
        let target = PathBuf::from(&file_path);
        if target != allowed || !target.exists() {
            return Err(AppError::Bad("安装文件无效或已被移除,请重新下载".into()));
        }

        match kind {
            AssetKind::WindowsInstaller => {
                // 安装包会覆盖 naive.exe 与主程序,必须先停进程并还原系统代理
                let _ = runtime.stop().await;
                crate::sysproxy::cleanup_on_exit(app).await;
                std::process::Command::new(&target)
                    .spawn()
                    .map_err(|e| AppError::Spawn(format!("启动安装程序失败: {e}")))?;
                app.exit(0);
            }
            AssetKind::MacosDmg => {
                use tauri_plugin_opener::OpenerExt;
                app.opener()
                    .open_path(target.to_string_lossy().into_owned(), None::<&str>)
                    .map_err(|e| AppError::Bad(format!("打开安装镜像失败: {e}")))?;
            }
            AssetKind::WindowsPortable | AssetKind::MacosPortable => {
                use tauri_plugin_opener::OpenerExt;
                let dir = target
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(std::env::temp_dir);
                app.opener()
                    .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
                    .map_err(|e| AppError::Bad(format!("打开下载目录失败: {e}")))?;
            }
        }
        Ok(())
    }
}

/// 纯 Rust FIPS 180-4 SHA-256 增量实现(零外部依赖)
pub struct Sha256 {
    state: [u32; 8],
    bit_len: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            bit_len: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.bit_len = self.bit_len.wrapping_add((data.len() as u64).wrapping_mul(8));
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let len_bits = self.bit_len;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&len_bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            let _ = write!(hex, "{word:08x}");
        }
        hex
    }

    fn compress(&mut self, block: &[u8; 64]) {
        #[rustfmt::skip]
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
            0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
            0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
            0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
            0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
            0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
            0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
        ];

        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        let empty = Sha256::new().finalize_hex();
        assert_eq!(
            empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let mut abc = Sha256::new();
        abc.update(b"abc");
        assert_eq!(
            abc.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut two_blocks = Sha256::new();
        two_blocks.update(b"abcdbcdecdefdefgefghfghighijhijk");
        two_blocks.update(b"ijkljklmklmnlmnomnopnopq");
        assert_eq!(
            two_blocks.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn version_comparison_handles_v_prefix_and_prerelease() {
        assert!(is_newer_version("0.2.0", "v0.2.1"));
        assert!(is_newer_version("0.2.0", "0.10.0"));
        assert!(is_newer_version("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
        assert!(!is_newer_version("0.2.0", "0.2.0-rc.1"));
    }

    #[test]
    fn asset_suffix_matches_all_platform_variants() {
        assert_eq!(
            expected_asset_suffix("windows", "x86_64", true),
            ("-windows-setup.exe", AssetKind::WindowsInstaller)
        );
        assert_eq!(
            expected_asset_suffix("windows", "x86_64", false),
            ("-windows-portable.zip", AssetKind::WindowsPortable)
        );
        assert_eq!(
            expected_asset_suffix("macos", "aarch64", true),
            ("-macos-arm64.dmg", AssetKind::MacosDmg)
        );
        assert_eq!(
            expected_asset_suffix("macos", "aarch64", false),
            ("-macos-arm64-portable.zip", AssetKind::MacosPortable)
        );
        assert_eq!(
            expected_asset_suffix("macos", "x86_64", true),
            ("-macos-x64.dmg", AssetKind::MacosDmg)
        );
        assert_eq!(
            expected_asset_suffix("macos", "x86_64", false),
            ("-macos-x64-portable.zip", AssetKind::MacosPortable)
        );
    }

    #[test]
    fn parse_checksum_supports_standard_and_binary_formats() {
        let body = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  naive-gui-0.2.0-windows-setup.exe
BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD *release/naive-gui-0.2.0-macos-arm64.dmg
";
        assert_eq!(
            parse_checksum_for(body, "naive-gui-0.2.0-windows-setup.exe").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            parse_checksum_for(body, "naive-gui-0.2.0-macos-arm64.dmg").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert!(parse_checksum_for(body, "other.zip").is_none());
    }

    #[test]
    fn validate_release_url_restricts_to_repo_https() {
        assert!(
            validate_release_url("https://github.com/iamlinhui/naive-gui/releases/tag/v0.2.0")
                .is_ok()
        );
        assert!(validate_release_url("https://evil.example/a.exe").is_err());
        assert!(validate_release_url("http://github.com/iamlinhui/naive-gui/releases").is_err());
    }
}
