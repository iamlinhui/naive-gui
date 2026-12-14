//! UWP(Microsoft Store 等 AppContainer 应用)回环豁免修复(§10.5)。
//!
//! 背景:UWP 应用运行在 AppContainer 中,系统默认禁止其连接回环地址(WFP 过滤)。
//! 系统代理指向 127.0.0.1 时,Store 连本机代理都无法建连(SYN 被丢,内核收不到
//! 任何请求),表现为"开系统代理后 Store 打不开"。实测(Win11 26300):
//! `<-loopback>` 写入 ProxyOverride 不能解除该限制;可靠方案是用
//! `CheckNetIsolation LoopbackExempt -a -n=<包族名>` 逐包豁免——需要管理员
//! (触发一次 UAC),豁免永久生效,新装的 UWP 应用需重跑。
//!
//! 实现:写临时 PS1 → `Start-Process -Verb RunAs` 提权执行(脚本循环
//! Get-AppxPackage 调 CheckNetIsolation,把 OK/FAIL 计数写入日志)→ 本进程
//! `-Wait` 等待后读回结果。UAC 被取消时提权启动失败且无日志,据此给出友好错误。

use serde_json::{json, Value};

use crate::error::{AppError, CmdResult};

/// 解析脚本日志 "OK=187 FAIL=0" → (187, 0)
fn parse_fix_log(content: &str) -> (usize, usize) {
    let mut ok = 0;
    let mut fail = 0;
    for part in content.split_whitespace() {
        if let Some(v) = part.strip_prefix("OK=") {
            ok = v.parse().unwrap_or(0);
        } else if let Some(v) = part.strip_prefix("FAIL=") {
            fail = v.parse().unwrap_or(0);
        }
    }
    (ok, fail)
}

#[cfg(windows)]
const SCRIPT_NAME: &str = "naive-gui-uwp-fix.ps1";
#[cfg(windows)]
const LOG_NAME: &str = "naive-gui-uwp-fix.log";

/// %LOG_PATH% 由 fix() 替换为实际日志路径(提权进程可能与本进程 TEMP 不同)
#[cfg(windows)]
const FIX_SCRIPT: &str = r#"$ErrorActionPreference = 'Continue'
$logPath = '%LOG_PATH%'
$ok = 0; $fail = 0
foreach ($p in Get-AppxPackage) {
  # 注意:-n= 参数必须作为单个整体字符串传递,否则 CheckNetIsolation 报"参数无效"
  $arg = "-n=$($p.PackageFamilyName)"
  & CheckNetIsolation.exe LoopbackExempt -a $arg *> $null
  if ($LASTEXITCODE -eq 0) { $ok++ } else { $fail++ }
}
"OK=$ok FAIL=$fail" | Set-Content -Path $logPath -Encoding UTF8
"#;

#[cfg(windows)]
pub async fn fix() -> CmdResult<Value> {
    let temp = std::env::temp_dir();
    let script = temp.join(SCRIPT_NAME);
    let log = temp.join(LOG_NAME);
    let _ = std::fs::remove_file(&log);
    // BOM 让 PS 5.1 按 UTF-8 读脚本(路径含非 ASCII 时不乱码)
    let body = "\u{feff}".to_string() + &FIX_SCRIPT.replace("%LOG_PATH%", &log.display().to_string());
    std::fs::write(&script, body)?;

    // 提权执行;-Wait 阻塞到脚本结束。RemoteSigned 足以运行本地写出的 .ps1。
    let inner = format!(
        "Start-Process powershell -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList \
         '-NoProfile -ExecutionPolicy RemoteSigned -File \"{}\"'",
        script.display()
    );
    let out = tokio::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &inner])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .await
        .map_err(|e| AppError::Spawn(e.to_string()))?;
    let _ = std::fs::remove_file(&script);

    if !out.status.success() && !log.exists() {
        // RunAs 失败的头号原因:用户在 UAC 弹窗点了"否"(stderr 可能是本地化编码,不作解析依据)
        return Err(AppError::Bad("UAC 授权被取消,未做任何修改".into()));
    }
    let content = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_file(&log);
    let (ok, fail) = parse_fix_log(&content);
    if ok == 0 && fail == 0 {
        return Err(AppError::Bad("修复脚本未产生结果(可能未发现任何 UWP 应用)".into()));
    }
    Ok(json!({ "ok": true, "packages": ok, "failed": fail }))
}

#[cfg(not(windows))]
pub async fn fix() -> CmdResult<Value> {
    Err(AppError::Bad("仅 Windows 需要此修复(其他平台无 UWP 回环限制)".into()))
}

#[cfg(test)]
mod tests {
    use super::parse_fix_log;

    #[test]
    fn parses_ok_fail_counts() {
        assert_eq!(parse_fix_log("OK=187 FAIL=0"), (187, 0));
        assert_eq!(parse_fix_log("OK=0 FAIL=2\r\n"), (0, 2));
        assert_eq!(parse_fix_log(""), (0, 0));
        assert_eq!(parse_fix_log("garbage"), (0, 0));
    }
}
