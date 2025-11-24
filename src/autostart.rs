use anyhow::{Context, Result};
use std::path::PathBuf;

const APP_NAME: &str = "com.byteowlz.tray";

/// Enable autostart on login
pub fn enable() -> Result<()> {
    let exe_path = std::env::current_exe()
        .context("Failed to get executable path")?;
    
    #[cfg(target_os = "macos")]
    {
        enable_macos(&exe_path)
    }
    
    #[cfg(target_os = "linux")]
    {
        enable_linux(&exe_path)
    }
    
    #[cfg(target_os = "windows")]
    {
        enable_windows(&exe_path)
    }
    
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        anyhow::bail!("Autostart not supported on this platform")
    }
}

/// Disable autostart on login
pub fn disable() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        disable_macos()
    }
    
    #[cfg(target_os = "linux")]
    {
        disable_linux()
    }
    
    #[cfg(target_os = "windows")]
    {
        disable_windows()
    }
    
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        anyhow::bail!("Autostart not supported on this platform")
    }
}

/// Check if autostart is enabled
pub fn is_enabled() -> Result<bool> {
    #[cfg(target_os = "macos")]
    {
        is_enabled_macos()
    }
    
    #[cfg(target_os = "linux")]
    {
        is_enabled_linux()
    }
    
    #[cfg(target_os = "windows")]
    {
        is_enabled_windows()
    }
    
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        Ok(false)
    }
}

// macOS implementation using LaunchAgent
#[cfg(target_os = "macos")]
fn get_plist_path() -> Result<PathBuf> {
    let home = dirs::home_dir().context("Could not determine home directory")?;
    Ok(home.join("Library/LaunchAgents").join(format!("{}.plist", APP_NAME)))
}

#[cfg(target_os = "macos")]
fn enable_macos(exe_path: &std::path::Path) -> Result<()> {
    let plist_path = get_plist_path()?;
    
    // Create LaunchAgents directory if it doesn't exist
    if let Some(parent) = plist_path.parent() {
        std::fs::create_dir_all(parent)
            .context("Failed to create LaunchAgents directory")?;
    }
    
    let home = dirs::home_dir()
        .map(|h| h.display().to_string())
        .unwrap_or_default();
    
    // Build environment variables section
    // Pass through XDG variables if they're set in the current environment
    let mut env_entries = Vec::new();
    
    // Pass through XDG variables if set
    if let Ok(val) = std::env::var("XDG_CONFIG_HOME") {
        env_entries.push(format!(r#"        <key>XDG_CONFIG_HOME</key>
        <string>{}</string>"#, val));
    }
    if let Ok(val) = std::env::var("XDG_STATE_HOME") {
        env_entries.push(format!(r#"        <key>XDG_STATE_HOME</key>
        <string>{}</string>"#, val));
    }
    if let Ok(val) = std::env::var("XDG_DATA_HOME") {
        env_entries.push(format!(r#"        <key>XDG_DATA_HOME</key>
        <string>{}</string>"#, val));
    }
    
    // Always include PATH with cargo bin
    env_entries.push(format!(r#"        <key>PATH</key>
        <string>{}/.cargo/bin:/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin</string>"#, home));
    
    let env_vars = if !env_entries.is_empty() {
        format!(r#"
    <key>EnvironmentVariables</key>
    <dict>
{}
    </dict>"#, env_entries.join("\n"))
    } else {
        String::new()
    };
    
    let plist_content = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>{}
    <key>StandardOutPath</key>
    <string>/tmp/tray.log</string>
    <key>StandardErrorPath</key>
    <string>/tmp/tray.err</string>
</dict>
</plist>
"#, APP_NAME, exe_path.display(), env_vars);
    
    std::fs::write(&plist_path, plist_content)
        .with_context(|| format!("Failed to write plist to {:?}", plist_path))?;
    
    tracing::info!("Created LaunchAgent at {:?}", plist_path);
    Ok(())
}

#[cfg(target_os = "macos")]
fn disable_macos() -> Result<()> {
    let plist_path = get_plist_path()?;
    
    if plist_path.exists() {
        std::fs::remove_file(&plist_path)
            .with_context(|| format!("Failed to remove plist at {:?}", plist_path))?;
        tracing::info!("Removed LaunchAgent at {:?}", plist_path);
    }
    
    Ok(())
}

#[cfg(target_os = "macos")]
fn is_enabled_macos() -> Result<bool> {
    let plist_path = get_plist_path()?;
    Ok(plist_path.exists())
}

// Linux implementation using XDG autostart
#[cfg(target_os = "linux")]
fn get_desktop_path() -> Result<PathBuf> {
    let config_dir = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            dirs::home_dir()
                .expect("Could not determine home directory")
                .join(".config")
        });
    
    Ok(config_dir.join("autostart").join("tray.desktop"))
}

#[cfg(target_os = "linux")]
fn enable_linux(exe_path: &std::path::Path) -> Result<()> {
    let desktop_path = get_desktop_path()?;
    
    // Create autostart directory if it doesn't exist
    if let Some(parent) = desktop_path.parent() {
        std::fs::create_dir_all(parent)
            .context("Failed to create autostart directory")?;
    }
    
    let desktop_content = format!(r#"[Desktop Entry]
Type=Application
Name=Tray Service Manager
Exec={}
Hidden=false
NoDisplay=false
X-GNOME-Autostart-enabled=true
Comment=System tray manager for daemonized applications
"#, exe_path.display());
    
    std::fs::write(&desktop_path, desktop_content)
        .with_context(|| format!("Failed to write desktop file to {:?}", desktop_path))?;
    
    tracing::info!("Created autostart entry at {:?}", desktop_path);
    Ok(())
}

#[cfg(target_os = "linux")]
fn disable_linux() -> Result<()> {
    let desktop_path = get_desktop_path()?;
    
    if desktop_path.exists() {
        std::fs::remove_file(&desktop_path)
            .with_context(|| format!("Failed to remove desktop file at {:?}", desktop_path))?;
        tracing::info!("Removed autostart entry at {:?}", desktop_path);
    }
    
    Ok(())
}

#[cfg(target_os = "linux")]
fn is_enabled_linux() -> Result<bool> {
    let desktop_path = get_desktop_path()?;
    Ok(desktop_path.exists())
}

// Windows implementation using Startup folder
#[cfg(target_os = "windows")]
fn get_shortcut_path() -> Result<PathBuf> {
    let appdata = std::env::var("APPDATA")
        .context("APPDATA environment variable not set")?;
    
    Ok(PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Startup")
        .join("Tray Service Manager.lnk"))
}

#[cfg(target_os = "windows")]
fn enable_windows(exe_path: &std::path::Path) -> Result<()> {
    let shortcut_path = get_shortcut_path()?;
    
    // Create a simple batch file as a workaround since creating .lnk files is complex
    // In production, you'd use the windows-rs crate to create proper shortcuts
    let bat_path = shortcut_path.with_extension("bat");
    
    let bat_content = format!("@echo off\nstart \"\" \"{}\"", exe_path.display());
    
    std::fs::write(&bat_path, bat_content)
        .with_context(|| format!("Failed to write startup script to {:?}", bat_path))?;
    
    tracing::info!("Created startup script at {:?}", bat_path);
    Ok(())
}

#[cfg(target_os = "windows")]
fn disable_windows() -> Result<()> {
    let shortcut_path = get_shortcut_path()?;
    let bat_path = shortcut_path.with_extension("bat");
    
    for path in [&shortcut_path, &bat_path] {
        if path.exists() {
            std::fs::remove_file(path)
                .with_context(|| format!("Failed to remove {:?}", path))?;
            tracing::info!("Removed startup entry at {:?}", path);
        }
    }
    
    Ok(())
}

#[cfg(target_os = "windows")]
fn is_enabled_windows() -> Result<bool> {
    let shortcut_path = get_shortcut_path()?;
    let bat_path = shortcut_path.with_extension("bat");
    
    Ok(shortcut_path.exists() || bat_path.exists())
}
