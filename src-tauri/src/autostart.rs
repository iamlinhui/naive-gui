//! 跨平台开机自启同步(零额外依赖)。
//! - Windows: HKCU\Software\Microsoft\Windows\CurrentVersion\Run\NaiveGUI
//! - macOS:   ~/Library/LaunchAgents/com.naive-gui.app.plist
//! - Linux:   ~/.config/autostart/naive-gui.desktop

use crate::error::{AppError, CmdResult};

#[cfg(target_os = "windows")]
pub fn sync(enabled: bool) -> CmdResult<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "NaiveGUI";

    if enabled {
        let exe = std::env::current_exe().map_err(|e| AppError::Bad(e.to_string()))?;
        let quoted = format!("\"{}\"", exe.display());
        let out = std::process::Command::new("reg")
            .args(["add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &quoted, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| AppError::Bad(format!("设置开机自启失败: {e}")))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(AppError::Bad(format!("设置开机自启失败: {err}")));
        }
    } else {
        // 未启用时若注册表项本不存在,reg delete 会返回非 0,视为幂等成功
        let _ = std::process::Command::new("reg")
            .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn sync(enabled: bool) -> CmdResult<()> {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| AppError::Bad("无法定位 HOME 目录".into()))?;
    let dir = home.join("Library").join("LaunchAgents");
    let plist = dir.join("com.naive-gui.app.plist");
    if enabled {
        let exe = std::env::current_exe().map_err(|e| AppError::Bad(e.to_string()))?;
        std::fs::create_dir_all(&dir)?;
        let body = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.naive-gui.app</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#,
            exe.display()
        );
        std::fs::write(&plist, body)?;
    } else if plist.exists() {
        let _ = std::fs::remove_file(&plist);
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn sync(enabled: bool) -> CmdResult<()> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
        })
        .ok_or_else(|| AppError::Bad("无法定位配置目录".into()))?;
    let dir = base.join("autostart");
    let desktop = dir.join("naive-gui.desktop");
    if enabled {
        let exe = std::env::current_exe().map_err(|e| AppError::Bad(e.to_string()))?;
        std::fs::create_dir_all(&dir)?;
        let body = format!(
            "[Desktop Entry]\nType=Application\nName=NaiveGUI\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&desktop, body)?;
    } else if desktop.exists() {
        let _ = std::fs::remove_file(&desktop);
    }
    Ok(())
}
