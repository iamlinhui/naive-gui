//! 持久化存储(DESIGN.md §6):原子写 + 损坏自愈。
//! profiles.json / settings.json / sysproxy.snapshot.json 都走这里。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::{AppError, CmdResult};

static WRITE_LOCK: Mutex<()> = Mutex::new(());

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}.{nanos}", std::process::id())
}

/// 原子写:串行写锁 + 唯一临时文件 + sync_all + 备份交换(防 Windows 删后崩溃丢数据)
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> CmdResult<()> {
    let _guard = WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let suffix = unique_suffix();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let tmp = path.with_file_name(format!(".{file_name}.{suffix}.tmp"));
    let data = serde_json::to_string_pretty(value)?;

    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
    }

    if cfg!(windows) && path.exists() {
        let bak = path.with_file_name(format!(".{file_name}.{suffix}.bak"));
        if bak.exists() {
            let _ = fs::remove_file(&bak);
        }
        fs::rename(path, &bak)?;
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::rename(&bak, path);
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Io(e));
        }
        let _ = fs::remove_file(&bak);
    } else if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(AppError::Io(e));
    }

    Ok(())
}

/// 读 JSON;损坏时把原文件备份为 *.corrupt-<ts> 并返回 Err(调用方决定重建)
pub fn read_json<T: DeserializeOwned>(path: &Path) -> CmdResult<T> {
    let data = fs::read_to_string(path).map_err(AppError::Io)?;
    match serde_json::from_str(&data) {
        Ok(v) => Ok(v),
        Err(e) => {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let backup = PathBuf::from(format!("{}.corrupt-{}", path.display(), ts));
            let _ = fs::rename(path, &backup);
            Err(AppError::Bad(format!(
                "配置文件损坏,已备份到 {}:{e}",
                backup.display()
            )))
        }
    }
}

/// 读 JSON;不存在返回默认值
pub fn read_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> CmdResult<T> {
    if !path.exists() {
        return Ok(T::default());
    }
    read_json(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Sample {
        name: String,
        count: u32,
    }

    #[test]
    fn write_json_atomic_creates_and_overwrites_cleanly() {
        let dir = std::env::temp_dir().join(format!("naive_gui_store_test_{}", unique_suffix()));
        let file = dir.join("sample.json");

        let v1 = Sample {
            name: "first".into(),
            count: 1,
        };
        write_json_atomic(&file, &v1).unwrap();
        let r1: Sample = read_json(&file).unwrap();
        assert_eq!(r1, v1);

        let v2 = Sample {
            name: "second".into(),
            count: 2,
        };
        write_json_atomic(&file, &v2).unwrap();
        let r2: Sample = read_json(&file).unwrap();
        assert_eq!(r2, v2);

        let _ = fs::remove_dir_all(&dir);
    }
}
