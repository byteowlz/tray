mod autostart;
mod config;
mod service;
mod tray;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use crossbeam_channel::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tray_icon::menu::MenuEvent;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use config::Config;
use service::ServiceManager;
use tray::{MenuAction, TrayManager};

#[derive(Parser)]
#[command(name = "tray")]
#[command(about = "System tray manager for daemonized applications")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// List all configured services and their status
    List,
    /// Start a service
    Start {
        /// Service name
        name: String,
    },
    /// Stop a service
    Stop {
        /// Service name
        name: String,
    },
    /// Restart a service
    Restart {
        /// Service name
        name: String,
    },
    /// Check status of all services
    Status,
    /// Show config file path
    Config,
    /// Reload configuration (signal running tray to reload)
    Reload,
    /// Enable or disable autostart on login
    Autostart {
        #[command(subcommand)]
        action: AutostartAction,
    },
}

#[derive(Subcommand)]
enum AutostartAction {
    /// Enable autostart on login
    Enable,
    /// Disable autostart on login
    Disable,
    /// Show autostart status
    Status,
}

fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(tracing::Level::INFO.into()),
        )
        .init();

    let cli = Cli::parse();

    // Load configuration
    let config = Config::load()?;

    match cli.command {
        Some(Commands::List) => {
            cmd_list(&config)?;
        }
        Some(Commands::Start { name }) => {
            cmd_start(&config, &name)?;
        }
        Some(Commands::Stop { name }) => {
            cmd_stop(&config, &name)?;
        }
        Some(Commands::Restart { name }) => {
            cmd_restart(&config, &name)?;
        }
        Some(Commands::Status) => {
            cmd_status(&config)?;
        }
        Some(Commands::Config) => {
            cmd_config()?;
        }
        Some(Commands::Reload) => {
            cmd_reload()?;
        }
        Some(Commands::Autostart { action }) => {
            cmd_autostart(action)?;
        }
        None => {
            // Run tray application
            run_tray(config)?;
        }
    }

    Ok(())
}

fn cmd_list(config: &Config) -> Result<()> {
    let mut manager = ServiceManager::new(config);
    manager.check_all_status();

    println!("Configured services:");
    for service in &manager.services {
        if service.installed {
            println!(
                "  {} {} - {}",
                service.status.symbol(),
                service.config.name,
                service.config.display_name()
            );
        } else {
            println!(
                "  [!] {} - {} (not installed)",
                service.config.name,
                service.config.display_name()
            );
        }
    }
    Ok(())
}

fn cmd_start(config: &Config, name: &str) -> Result<()> {
    let mut manager = ServiceManager::new(config);
    manager.start_service(name)?;
    println!("Started service: {}", name);
    Ok(())
}

fn cmd_stop(config: &Config, name: &str) -> Result<()> {
    let mut manager = ServiceManager::new(config);
    manager.stop_service(name)?;
    println!("Stopped service: {}", name);
    Ok(())
}

fn cmd_restart(config: &Config, name: &str) -> Result<()> {
    let mut manager = ServiceManager::new(config);
    manager.restart_service(name)?;
    println!("Restarted service: {}", name);
    Ok(())
}

fn cmd_status(config: &Config) -> Result<()> {
    let mut manager = ServiceManager::new(config);
    manager.check_all_status();

    println!("Service status:");
    for service in &manager.services {
        println!(
            "  {} {}: {}",
            service.status.symbol(),
            service.config.display_name(),
            service.status.as_str()
        );
    }
    Ok(())
}

fn cmd_config() -> Result<()> {
    let path = Config::config_path()?;
    println!("Config file: {}", path.display());
    Ok(())
}

fn cmd_reload() -> Result<()> {
    // Create a signal file that the running tray will detect
    let signal_path = get_reload_signal_path()?;
    
    if let Some(parent) = signal_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    
    std::fs::write(&signal_path, "reload")?;
    println!("Reload signal sent");
    Ok(())
}

fn get_reload_signal_path() -> Result<std::path::PathBuf> {
    let state_dir = std::env::var("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            dirs::state_dir().unwrap_or_else(|| {
                dirs::home_dir()
                    .expect("Could not determine home directory")
                    .join(".local")
                    .join("state")
            })
        });
    
    Ok(state_dir.join("tray").join("reload.signal"))
}

fn cmd_autostart(action: AutostartAction) -> Result<()> {
    match action {
        AutostartAction::Enable => {
            autostart::enable()?;
            println!("Autostart enabled");
        }
        AutostartAction::Disable => {
            autostart::disable()?;
            println!("Autostart disabled");
        }
        AutostartAction::Status => {
            let enabled = autostart::is_enabled()?;
            if enabled {
                println!("Autostart is enabled");
            } else {
                println!("Autostart is disabled");
            }
        }
    }
    Ok(())
}

/// Open a URL in the default browser
fn open_url(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .context("Failed to open URL")?;
    }
    
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .context("Failed to open URL")?;
    }
    
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", url])
            .spawn()
            .context("Failed to open URL")?;
    }
    
    Ok(())
}

fn run_tray(config: Config) -> Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let service_manager = Arc::new(Mutex::new(ServiceManager::new(&config)));
    
    // Initial status check
    {
        let mut manager = service_manager.lock().unwrap();
        manager.check_all_status();
    }

    let mut app = TrayApp::new(config, service_manager)?;
    
    event_loop.run_app(&mut app)?;

    Ok(())
}

struct TrayApp {
    config: Config,
    service_manager: Arc<Mutex<ServiceManager>>,
    tray_manager: Option<TrayManager>,
    last_check: Instant,
    menu_event_receiver: Receiver<MenuEvent>,
}

impl TrayApp {
    fn new(config: Config, service_manager: Arc<Mutex<ServiceManager>>) -> Result<Self> {
        let menu_event_receiver = MenuEvent::receiver().clone();
        
        Ok(Self {
            config,
            service_manager,
            tray_manager: None,
            last_check: Instant::now(),
            menu_event_receiver,
        })
    }

    fn handle_action(&mut self, action: MenuAction) -> bool {
        match action {
            MenuAction::Start(name) => {
                let mut manager = self.service_manager.lock().unwrap();
                if let Err(e) = manager.start_service(&name) {
                    tracing::error!("Failed to start {}: {}", name, e);
                }
                drop(manager);
                self.refresh_status();
            }
            MenuAction::StartVariant(name, variant) => {
                let mut manager = self.service_manager.lock().unwrap();
                if let Err(e) = manager.start_service_variant(&name, &variant) {
                    tracing::error!("Failed to start {} ({}): {}", name, variant, e);
                }
                drop(manager);
                self.refresh_status();
            }
            MenuAction::Stop(name) => {
                let mut manager = self.service_manager.lock().unwrap();
                if let Err(e) = manager.stop_service(&name) {
                    tracing::error!("Failed to stop {}: {}", name, e);
                }
                drop(manager);
                self.refresh_status();
            }
            MenuAction::Restart(name) => {
                let mut manager = self.service_manager.lock().unwrap();
                if let Err(e) = manager.restart_service(&name) {
                    tracing::error!("Failed to restart {}: {}", name, e);
                }
                drop(manager);
                self.refresh_status();
            }
            MenuAction::Install(name) => {
                let manager = self.service_manager.lock().unwrap();
                if let Some(service) = manager.get_service(&name) {
                    if let Some(ref url) = service.config.install_url {
                        if let Err(e) = open_url(url) {
                            tracing::error!("Failed to open URL {}: {}", url, e);
                        }
                    }
                }
            }
            MenuAction::RefreshStatus => {
                self.refresh_status();
            }
            MenuAction::ReloadConfig => {
                match Config::load() {
                    Ok(new_config) => {
                        self.config = new_config.clone();
                        let mut manager = ServiceManager::new(&new_config);
                        manager.check_all_status();
                        *self.service_manager.lock().unwrap() = manager;
                        
                        if let Some(ref tray) = self.tray_manager {
                            let _ = tray.rebuild_menu();
                        }
                        
                        tracing::info!("Configuration reloaded");
                    }
                    Err(e) => {
                        tracing::error!("Failed to reload config: {}", e);
                    }
                }
            }
            MenuAction::Quit => {
                return true;
            }
        }
        false
    }

    fn refresh_status(&mut self) {
        {
            let mut manager = self.service_manager.lock().unwrap();
            manager.check_all_status();
        }
        
        if let Some(ref tray) = self.tray_manager {
            if let Err(e) = tray.rebuild_menu() {
                tracing::error!("Failed to rebuild menu: {}", e);
            }
        }
        
        self.last_check = Instant::now();
    }

    fn check_periodic_refresh(&mut self) {
        let check_interval = Duration::from_secs(self.config.general.check_interval);
        if self.last_check.elapsed() >= check_interval {
            self.refresh_status();
        }
    }

    fn check_reload_signal(&mut self) -> bool {
        if let Ok(signal_path) = get_reload_signal_path() {
            if signal_path.exists() {
                // Remove the signal file
                let _ = std::fs::remove_file(&signal_path);
                
                // Reload configuration
                match Config::load() {
                    Ok(new_config) => {
                        self.config = new_config.clone();
                        let mut manager = ServiceManager::new(&new_config);
                        manager.check_all_status();
                        *self.service_manager.lock().unwrap() = manager;
                        
                        if let Some(ref tray) = self.tray_manager {
                            let _ = tray.rebuild_menu();
                        }
                        
                        tracing::info!("Configuration reloaded");
                    }
                    Err(e) => {
                        tracing::error!("Failed to reload config: {}", e);
                    }
                }
                return true;
            }
        }
        false
    }
}

impl ApplicationHandler for TrayApp {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        // Create tray icon when the app resumes
        if self.tray_manager.is_none() {
            match TrayManager::new(Arc::clone(&self.service_manager)) {
                Ok(tray) => {
                    self.tray_manager = Some(tray);
                    tracing::info!("Tray icon created");
                }
                Err(e) => {
                    tracing::error!("Failed to create tray icon: {}", e);
                }
            }
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        _event: WindowEvent,
    ) {
        // We don't have any windows, just a tray icon
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Process menu events
        while let Ok(event) = self.menu_event_receiver.try_recv() {
            if let Some(ref tray) = self.tray_manager {
                if let Some(action) = tray.handle_menu_event(&event) {
                    if self.handle_action(action) {
                        event_loop.exit();
                        return;
                    }
                }
            }
        }

        // Check for reload signal
        self.check_reload_signal();

        // Check for periodic status refresh
        self.check_periodic_refresh();

        // Set a wake-up timeout for periodic checks
        let next_check = Duration::from_secs(1);
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + next_check,
        ));
    }
}
