use anyhow::Result;
use std::sync::{Arc, Mutex};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    Icon, TrayIcon, TrayIconBuilder,
};

use crate::service::{ServiceManager, ServiceStatus};

/// Menu item IDs for service actions
#[derive(Debug, Clone)]
pub enum MenuAction {
    Start(String),
    StartVariant(String, String), // service name, variant name
    Stop(String),
    Restart(String),
    Install(String), // Open install URL
    RefreshStatus,
    ReloadConfig,
    Quit,
}

impl MenuAction {
    fn to_id(&self) -> String {
        match self {
            MenuAction::Start(name) => format!("start:{}", name),
            MenuAction::StartVariant(name, variant) => format!("start:{}:{}", name, variant),
            MenuAction::Stop(name) => format!("stop:{}", name),
            MenuAction::Restart(name) => format!("restart:{}", name),
            MenuAction::Install(name) => format!("install:{}", name),
            MenuAction::RefreshStatus => "refresh".to_string(),
            MenuAction::ReloadConfig => "reload".to_string(),
            MenuAction::Quit => "quit".to_string(),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        if id == "refresh" {
            return Some(MenuAction::RefreshStatus);
        }
        if id == "reload" {
            return Some(MenuAction::ReloadConfig);
        }
        if id == "quit" {
            return Some(MenuAction::Quit);
        }
        if let Some(rest) = id.strip_prefix("start:") {
            // Check if it's a variant (has two colons)
            if let Some((name, variant)) = rest.split_once(':') {
                return Some(MenuAction::StartVariant(name.to_string(), variant.to_string()));
            }
            return Some(MenuAction::Start(rest.to_string()));
        }
        if let Some(name) = id.strip_prefix("stop:") {
            return Some(MenuAction::Stop(name.to_string()));
        }
        if let Some(name) = id.strip_prefix("restart:") {
            return Some(MenuAction::Restart(name.to_string()));
        }
        if let Some(name) = id.strip_prefix("install:") {
            return Some(MenuAction::Install(name.to_string()));
        }
        None
    }
}

pub struct TrayManager {
    _tray_icon: TrayIcon,
    service_manager: Arc<Mutex<ServiceManager>>,
}

impl TrayManager {
    pub fn new(service_manager: Arc<Mutex<ServiceManager>>) -> Result<Self> {
        let icon = Self::load_icon()?;
        let menu = Self::build_menu(&service_manager.lock().unwrap())?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Service Manager")
            .with_icon(icon)
            .with_menu_on_left_click(true)
            .build()?;

        Ok(Self {
            _tray_icon: tray_icon,
            service_manager,
        })
    }

    fn load_icon() -> Result<Icon> {
        // Embed the icon directly into the binary
        // White icon on transparent background for menu bar
        const ICON_DATA: &[u8] = include_bytes!("../logo/tray_icon_white_44.png");
        
        let img = image::load_from_memory(ICON_DATA)?;
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        let icon = Icon::from_rgba(rgba.into_raw(), width, height)?;
        Ok(icon)
    }



    fn build_menu(service_manager: &ServiceManager) -> Result<Menu> {
        let menu = Menu::new();

        // Add service submenus
        for service in &service_manager.services {
            if service.installed {
                // Service is installed - show normal controls
                let status_text = format!(
                    "{} {}",
                    service.status.symbol(),
                    service.config.display_name()
                );

                let submenu = Submenu::new(&status_text, true);

                // Start action(s)
                if service.config.start_variants.is_empty() {
                    // Single start command
                    let start_item = MenuItem::with_id(
                        MenuAction::Start(service.config.name.clone()).to_id(),
                        "Start",
                        service.status != ServiceStatus::Running,
                        None,
                    );
                    submenu.append(&start_item)?;
                } else {
                    // Multiple start variants - create a submenu
                    let start_submenu = Submenu::with_id(
                        format!("start_menu:{}", service.config.name),
                        "Start",
                        service.status != ServiceStatus::Running,
                    );
                    
                    for variant in &service.config.start_variants {
                        let variant_item = MenuItem::with_id(
                            MenuAction::StartVariant(
                                service.config.name.clone(),
                                variant.name.clone(),
                            ).to_id(),
                            &variant.name,
                            service.status != ServiceStatus::Running,
                            None,
                        );
                        start_submenu.append(&variant_item)?;
                    }
                    
                    submenu.append(&start_submenu)?;
                }

                // Stop action
                let stop_item = MenuItem::with_id(
                    MenuAction::Stop(service.config.name.clone()).to_id(),
                    "Stop",
                    service.status == ServiceStatus::Running,
                    None,
                );
                submenu.append(&stop_item)?;

                // Restart action
                let restart_item = MenuItem::with_id(
                    MenuAction::Restart(service.config.name.clone()).to_id(),
                    "Restart",
                    service.status == ServiceStatus::Running,
                    None,
                );
                submenu.append(&restart_item)?;

                menu.append(&submenu)?;
            } else {
                // Service is not installed - show install option
                let status_text = format!(
                    "◻ {}",
                    service.config.display_name()
                );

                let submenu = Submenu::new(&status_text, true);

                // Install action (opens URL)
                if service.config.install_url.is_some() {
                    let install_item = MenuItem::with_id(
                        MenuAction::Install(service.config.name.clone()).to_id(),
                        "Install...",
                        true,
                        None,
                    );
                    submenu.append(&install_item)?;
                } else {
                    let no_install = MenuItem::new("Not available", false, None);
                    submenu.append(&no_install)?;
                }

                menu.append(&submenu)?;
            }
        }

        // Separator
        menu.append(&PredefinedMenuItem::separator())?;

        // Refresh status
        let refresh_item = MenuItem::with_id(
            MenuAction::RefreshStatus.to_id(),
            "Refresh Status",
            true,
            None,
        );
        menu.append(&refresh_item)?;

        // Reload config
        let reload_item = MenuItem::with_id(
            MenuAction::ReloadConfig.to_id(),
            "Reload Config",
            true,
            None,
        );
        menu.append(&reload_item)?;

        // Separator
        menu.append(&PredefinedMenuItem::separator())?;

        // Quit
        let quit_item = MenuItem::with_id(
            MenuAction::Quit.to_id(),
            "Quit",
            true,
            None,
        );
        menu.append(&quit_item)?;

        Ok(menu)
    }

    /// Rebuild the menu to reflect current service status
    pub fn rebuild_menu(&self) -> Result<()> {
        let service_manager = self.service_manager.lock().unwrap();
        let menu = Self::build_menu(&service_manager)?;
        self._tray_icon.set_menu(Some(Box::new(menu)));
        Ok(())
    }

    /// Handle a menu event and return the action
    pub fn handle_menu_event(&self, event: &MenuEvent) -> Option<MenuAction> {
        MenuAction::from_id(event.id.0.as_str())
    }
}
