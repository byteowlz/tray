use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub services: Vec<ServiceConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    /// Interval in seconds between status checks
    #[serde(default = "default_check_interval")]
    pub check_interval: u64,
    /// Whether to show notifications for status changes
    #[serde(default = "default_true")]
    pub notifications: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            check_interval: default_check_interval(),
            notifications: true,
        }
    }
}

fn default_check_interval() -> u64 {
    10
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceConfig {
    /// Internal service name (used as identifier)
    pub name: String,
    /// Display name shown in the tray menu
    #[serde(default)]
    pub display_name: Option<String>,
    /// Command to start the service (used if no variants defined)
    #[serde(default)]
    pub start_command: Option<String>,
    /// Command to stop the service
    pub stop_command: String,
    /// Optional command to restart (defaults to stop + start)
    #[serde(default)]
    pub restart_command: Option<String>,
    /// Optional command to check status (should exit 0 if running)
    #[serde(default)]
    pub status_command: Option<String>,
    /// PID file path to check for running status
    #[serde(default)]
    pub pid_file: Option<String>,
    /// Port to check for running status
    #[serde(default)]
    pub check_port: Option<u16>,
    /// Process name to check (uses pgrep)
    #[serde(default)]
    pub process_name: Option<String>,
    /// Whether this service is enabled
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Multiple start variants (e.g., different server modes)
    #[serde(default)]
    pub start_variants: Vec<StartVariant>,
    /// Binary name to check if installed (defaults to service name)
    #[serde(default)]
    pub binary_name: Option<String>,
    /// URL to installation instructions
    #[serde(default)]
    pub install_url: Option<String>,
}

impl ServiceConfig {
    /// Check if the service binary is installed
    pub fn is_installed(&self) -> bool {
        let binary = self.binary_name.as_deref().unwrap_or(&self.name);
        
        // First check common installation paths directly
        // (LaunchAgents don't have the same PATH as interactive shells)
        let common_paths = [
            dirs::home_dir().map(|h| h.join(".cargo/bin").join(binary)),
            Some(std::path::PathBuf::from("/usr/local/bin").join(binary)),
            Some(std::path::PathBuf::from("/opt/homebrew/bin").join(binary)),
        ];
        
        for path in common_paths.into_iter().flatten() {
            if path.exists() {
                return true;
            }
        }
        
        // Fall back to which/where
        #[cfg(unix)]
        let result = std::process::Command::new("which")
            .arg(binary)
            .output();
        
        #[cfg(windows)]
        let result = std::process::Command::new("where")
            .arg(binary)
            .output();
        
        result.map(|o| o.status.success()).unwrap_or(false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartVariant {
    /// Display name for this variant
    pub name: String,
    /// Command to start this variant
    pub command: String,
}

impl ServiceConfig {
    pub fn display_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }
}

impl Config {
    /// Load configuration from the default config file location
    pub fn load() -> Result<Self> {
        let config_path = Self::config_path()?;

        if !config_path.exists() {
            // Create default config
            let default_config = Self::default();
            default_config.save()?;
            tracing::info!("Created default config at {:?}", config_path);
            return Ok(default_config);
        }

        let config_str = std::fs::read_to_string(&config_path)
            .with_context(|| format!("Failed to read config from {:?}", config_path))?;

        let config: Config = toml::from_str(&config_str)
            .with_context(|| format!("Failed to parse config from {:?}", config_path))?;

        Ok(config)
    }

    /// Save configuration to the default config file location
    pub fn save(&self) -> Result<()> {
        let config_path = Self::config_path()?;

        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create config directory {:?}", parent))?;
        }

        let config_str = toml::to_string_pretty(self)
            .context("Failed to serialize config")?;

        std::fs::write(&config_path, config_str)
            .with_context(|| format!("Failed to write config to {:?}", config_path))?;

        Ok(())
    }

    /// Get the config file path
    pub fn config_path() -> Result<PathBuf> {
        let config_dir = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                dirs::config_dir().unwrap_or_else(|| {
                    dirs::home_dir()
                        .expect("Could not determine home directory")
                        .join(".config")
                })
            });

        Ok(config_dir.join("tray").join("config.toml"))
    }

    /// Get the state directory path
    pub fn state_dir() -> Result<PathBuf> {
        let state_dir = std::env::var("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                dirs::state_dir().unwrap_or_else(|| {
                    dirs::home_dir()
                        .expect("Could not determine home directory")
                        .join(".local")
                        .join("state")
                })
            });

        let dir = state_dir.join("tray");
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create state directory {:?}", dir))?;

        Ok(dir)
    }

    /// Expand shell variables and ~ in a path string
    pub fn expand_path(path: &str) -> String {
        shellexpand::full(path)
            .map(|s| s.into_owned())
            .unwrap_or_else(|_| path.to_string())
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            services: vec![
                ServiceConfig {
                    name: "kokorox".to_string(),
                    display_name: Some("Kokoro TTS".to_string()),
                    start_command: None,
                    stop_command: "pkill -f koko".to_string(),
                    restart_command: None,
                    status_command: None,
                    pid_file: None,
                    check_port: Some(3000),
                    process_name: Some("koko".to_string()),
                    enabled: true,
                    start_variants: vec![
                        StartVariant {
                            name: "OpenAI API".to_string(),
                            command: "koko openai --ip 0.0.0.0 --port 3000".to_string(),
                        },
                        StartVariant {
                            name: "WebSocket".to_string(),
                            command: "koko websocket --ip 0.0.0.0 --port 3000".to_string(),
                        },
                    ],
                    binary_name: Some("koko".to_string()),
                    install_url: Some("https://github.com/WismutHansen/kokorox".to_string()),
                },
                ServiceConfig {
                    name: "ears".to_string(),
                    display_name: Some("eaRS Transcription".to_string()),
                    start_command: Some("ears server start".to_string()),
                    stop_command: "ears server stop".to_string(),
                    restart_command: None,
                    status_command: None,
                    pid_file: Some("$XDG_STATE_HOME/ears/server.pid".to_string()),
                    check_port: None,
                    process_name: None,
                    enabled: true,
                    start_variants: vec![],
                    binary_name: Some("ears".to_string()),
                    install_url: Some("https://github.com/byteowlz/eaRS".to_string()),
                },
                ServiceConfig {
                    name: "mmry".to_string(),
                    display_name: Some("Memory Service".to_string()),
                    start_command: Some("mmry service start".to_string()),
                    stop_command: "mmry service stop".to_string(),
                    restart_command: None,
                    status_command: Some("mmry service status".to_string()),
                    pid_file: None,
                    check_port: None,
                    process_name: None,
                    enabled: true,
                    start_variants: vec![],
                    binary_name: Some("mmry".to_string()),
                    install_url: Some("https://github.com/byteowlz/mmry".to_string()),
                },
                ServiceConfig {
                    name: "lst-syncd".to_string(),
                    display_name: Some("LST Sync Daemon".to_string()),
                    start_command: Some("lst sync start".to_string()),
                    stop_command: "lst sync stop".to_string(),
                    restart_command: None,
                    status_command: Some("lst sync status".to_string()),
                    pid_file: None,
                    check_port: None,
                    process_name: Some("lst-syncd".to_string()),
                    enabled: true,
                    start_variants: vec![],
                    binary_name: Some("lst-syncd".to_string()),
                    install_url: Some("https://github.com/WismutHansen/lst".to_string()),
                },
            ],
        }
    }
}
