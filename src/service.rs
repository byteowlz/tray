use anyhow::{Context, Result};
use std::net::TcpStream;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::config::{Config, ServiceConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceStatus {
    Running,
    Stopped,
    Starting,
    Stopping,
    Unknown,
}

impl ServiceStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ServiceStatus::Running => "Running",
            ServiceStatus::Stopped => "Stopped",
            ServiceStatus::Starting => "Starting",
            ServiceStatus::Stopping => "Stopping",
            ServiceStatus::Unknown => "Unknown",
        }
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            ServiceStatus::Running => "●",
            ServiceStatus::Stopped => "○",
            ServiceStatus::Starting => "◐",
            ServiceStatus::Stopping => "◐",
            ServiceStatus::Unknown => "◌",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Service {
    pub config: ServiceConfig,
    pub status: ServiceStatus,
    pub installed: bool,
}

impl Service {
    pub fn new(config: ServiceConfig) -> Self {
        let installed = config.is_installed();
        Self {
            config,
            status: if installed { ServiceStatus::Unknown } else { ServiceStatus::Stopped },
            installed,
        }
    }

    /// Recheck if the service is installed
    pub fn check_installed(&mut self) {
        self.installed = self.config.is_installed();
    }

    /// Check the current status of the service
    pub fn check_status(&mut self) -> ServiceStatus {
        self.status = self.determine_status();
        self.status
    }

    fn determine_status(&self) -> ServiceStatus {
        // Try status command first
        if let Some(ref status_cmd) = self.config.status_command {
            if self.run_status_command(status_cmd) {
                return ServiceStatus::Running;
            }
        }

        // Try PID file check
        if let Some(ref pid_file) = self.config.pid_file {
            let expanded = Config::expand_path(pid_file);
            if self.check_pid_file(&expanded) {
                return ServiceStatus::Running;
            }
        }

        // Try port check
        if let Some(port) = self.config.check_port {
            if self.check_port(port) {
                return ServiceStatus::Running;
            }
        }

        // Try process name check
        if let Some(ref process_name) = self.config.process_name {
            if self.check_process(process_name) {
                return ServiceStatus::Running;
            }
        }

        // If we have at least one check method configured, report as stopped
        if self.config.status_command.is_some()
            || self.config.pid_file.is_some()
            || self.config.check_port.is_some()
            || self.config.process_name.is_some()
        {
            return ServiceStatus::Stopped;
        }

        ServiceStatus::Unknown
    }

    fn run_status_command(&self, cmd: &str) -> bool {
        Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .env("PATH", Self::get_path_env())
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    fn check_pid_file(&self, path: &str) -> bool {
        let path = Path::new(path);
        if !path.exists() {
            return false;
        }

        // Read PID and check if process exists
        if let Ok(pid_str) = std::fs::read_to_string(path) {
            if let Ok(pid) = pid_str.trim().parse::<i32>() {
                return self.process_exists(pid);
            }
        }

        false
    }

    fn process_exists(&self, pid: i32) -> bool {
        // Use kill -0 to check if process exists
        Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    fn check_port(&self, port: u16) -> bool {
        TcpStream::connect_timeout(
            &format!("127.0.0.1:{}", port).parse().unwrap(),
            Duration::from_millis(100),
        )
        .is_ok()
    }

    fn check_process(&self, name: &str) -> bool {
        Command::new("pgrep")
            .arg("-x")
            .arg(name)
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    /// Start the service with the default or first available command
    pub fn start(&mut self) -> Result<()> {
        // Use default start_command or first variant
        let command = if let Some(ref cmd) = self.config.start_command {
            cmd.clone()
        } else if let Some(variant) = self.config.start_variants.first() {
            variant.command.clone()
        } else {
            anyhow::bail!("No start command configured for {}", self.config.name);
        };

        self.start_with_command(&command)
    }

    /// Start the service with a specific variant by name
    pub fn start_variant(&mut self, variant_name: &str) -> Result<()> {
        let command = self.config.start_variants
            .iter()
            .find(|v| v.name == variant_name)
            .map(|v| v.command.clone())
            .with_context(|| format!("Variant '{}' not found for {}", variant_name, self.config.name))?;

        self.start_with_command(&command)
    }

    /// Get PATH environment with common binary locations
    fn get_path_env() -> String {
        let home = dirs::home_dir().map(|h| h.display().to_string()).unwrap_or_default();
        let current_path = std::env::var("PATH").unwrap_or_default();
        
        #[cfg(target_os = "windows")]
        {
            // Windows: cargo bin uses backslashes
            format!(
                "{}\\.cargo\\bin;{}",
                home,
                current_path
            )
        }
        
        #[cfg(target_os = "macos")]
        {
            // macOS: include homebrew paths (both Intel and Apple Silicon)
            format!(
                "{}/.cargo/bin:/usr/local/bin:/opt/homebrew/bin:{}",
                home,
                current_path
            )
        }
        
        #[cfg(target_os = "linux")]
        {
            // Linux: cargo bin and common locations
            format!(
                "{}/.cargo/bin:/usr/local/bin:{}",
                home,
                current_path
            )
        }
        
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            // Fallback for other platforms
            format!(
                "{}/.cargo/bin:{}",
                home,
                current_path
            )
        }
    }

    /// Start the service with a specific command
    fn start_with_command(&mut self, command: &str) -> Result<()> {
        tracing::info!("Starting service: {} with command: {}", self.config.name, command);
        self.status = ServiceStatus::Starting;

        let result = Command::new("sh")
            .arg("-c")
            .arg(command)
            .env("PATH", Self::get_path_env())
            .spawn()
            .with_context(|| format!("Failed to start service {}", self.config.name));

        match result {
            Ok(mut child) => {
                // Don't wait for the child, let it run in background
                // Detach by not waiting
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                
                // Give it a moment to start
                std::thread::sleep(Duration::from_millis(500));
                self.check_status();
                Ok(())
            }
            Err(e) => {
                self.status = ServiceStatus::Stopped;
                Err(e)
            }
        }
    }

    /// Stop the service
    pub fn stop(&mut self) -> Result<()> {
        tracing::info!("Stopping service: {}", self.config.name);
        self.status = ServiceStatus::Stopping;

        let output = Command::new("sh")
            .arg("-c")
            .arg(&self.config.stop_command)
            .env("PATH", Self::get_path_env())
            .output()
            .with_context(|| format!("Failed to stop service {}", self.config.name))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!("Stop command returned error: {}", stderr);
        }

        // Give it a moment to stop
        std::thread::sleep(Duration::from_millis(500));
        self.check_status();
        Ok(())
    }

    /// Restart the service
    pub fn restart(&mut self) -> Result<()> {
        tracing::info!("Restarting service: {}", self.config.name);

        if let Some(ref restart_cmd) = self.config.restart_command {
            // Use custom restart command
            self.status = ServiceStatus::Starting;
            
            Command::new("sh")
                .arg("-c")
                .arg(restart_cmd)
                .spawn()
                .with_context(|| format!("Failed to restart service {}", self.config.name))?;

            std::thread::sleep(Duration::from_millis(500));
            self.check_status();
        } else {
            // Default: stop then start
            self.stop()?;
            std::thread::sleep(Duration::from_millis(500));
            self.start()?;
        }

        Ok(())
    }
}

#[derive(Debug)]
pub struct ServiceManager {
    pub services: Vec<Service>,
}

impl ServiceManager {
    pub fn new(config: &Config) -> Self {
        let services = config
            .services
            .iter()
            .filter(|s| s.enabled)
            .cloned()
            .map(Service::new)
            .collect();

        Self { services }
    }

    /// Check status of all services
    pub fn check_all_status(&mut self) {
        for service in &mut self.services {
            service.check_status();
        }
    }

    /// Get a service by name
    pub fn get_service(&self, name: &str) -> Option<&Service> {
        self.services.iter().find(|s| s.config.name == name)
    }

    /// Get a mutable service by name
    pub fn get_service_mut(&mut self, name: &str) -> Option<&mut Service> {
        self.services.iter_mut().find(|s| s.config.name == name)
    }

    /// Start a service by name
    pub fn start_service(&mut self, name: &str) -> Result<()> {
        let service = self
            .get_service_mut(name)
            .with_context(|| format!("Service not found: {}", name))?;
        service.start()
    }

    /// Start a service with a specific variant
    pub fn start_service_variant(&mut self, name: &str, variant: &str) -> Result<()> {
        let service = self
            .get_service_mut(name)
            .with_context(|| format!("Service not found: {}", name))?;
        service.start_variant(variant)
    }

    /// Stop a service by name
    pub fn stop_service(&mut self, name: &str) -> Result<()> {
        let service = self
            .get_service_mut(name)
            .with_context(|| format!("Service not found: {}", name))?;
        service.stop()
    }

    /// Restart a service by name
    pub fn restart_service(&mut self, name: &str) -> Result<()> {
        let service = self
            .get_service_mut(name)
            .with_context(|| format!("Service not found: {}", name))?;
        service.restart()
    }
}
