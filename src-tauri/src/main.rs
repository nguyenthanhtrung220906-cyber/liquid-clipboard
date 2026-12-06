#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod startup;
mod window_state;

use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, WebviewWindow, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use window_state::WindowState;

#[derive(Default)]
struct NativeState {
    hotkey_unavailable: AtomicBool,
    hotkey_id: AtomicU32,
    glass: AtomicBool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct WindowStatus {
    topmost: bool,
    glass: bool,
    hotkey_unavailable: bool,
    hotkey: String,
    tint: String,
    theme: String,
    startup: bool,
    version: &'static str,
}

#[tauri::command]
fn window_status(window: WebviewWindow) -> WindowStatus {
    let native = window.state::<NativeState>();
    let state = window.state::<WindowState>();
    let preferences = state
        .preferences
        .lock()
        .expect("window preferences")
        .clone();
    WindowStatus {
        topmost: preferences.topmost,
        glass: native.glass.load(Ordering::Relaxed),
        hotkey_unavailable: native.hotkey_unavailable.load(Ordering::Relaxed),
        hotkey: preferences.hotkey,
        tint: preferences.tint,
        theme: preferences.theme,
        startup: startup::enabled(),
        version: env!("CARGO_PKG_VERSION"),
    }
}

fn parse_hotkey(value: &str) -> Result<Shortcut, &'static str> {
    if value.len() > 64 {
        return Err("Shortcut is too long.");
    }
    let value = value.trim();
    let shortcut = value
        .parse::<Shortcut>()
        .map_err(|_| "Enter a shortcut such as Alt+V.")?;
    if shortcut.mods.is_empty() {
        return Err("Use a modifier such as Alt or Ctrl.");
    }
    Ok(shortcut)
}

#[tauri::command]
fn window_preference(window: WebviewWindow, key: &str, value: &str) -> Result<(), String> {
    let state = window.state::<WindowState>();
    match key {
        "startup" => {
            let enabled = match value {
                "true" => true,
                "false" => false,
                _ => return Err("Invalid startup setting.".into()),
            };
            startup::set_enabled(enabled)
                .map_err(|_| "Could not update the Windows Startup shortcut.")?;
        }
        "hotkey" => {
            let target = parse_hotkey(value)?;
            let old_value = state
                .preferences
                .lock()
                .expect("window preferences")
                .hotkey
                .clone();
            let old = parse_hotkey(&old_value).ok();
            let native = window.state::<NativeState>();
            if native.hotkey_id.load(Ordering::Relaxed) == target.id() {
                return Ok(());
            }
            let manager = window.app_handle().global_shortcut();
            manager.register(target).map_err(|_| "That shortcut is already in use or unavailable. The previous shortcut is still selected.")?;
            state.preferences.lock().expect("window preferences").hotkey = value.trim().into();
            if state.save().is_err() {
                state.preferences.lock().expect("window preferences").hotkey = old_value;
                let _ = manager.unregister(target);
                return Err("Could not save the shortcut.".into());
            }
            let previous = native.hotkey_id.swap(target.id(), Ordering::Relaxed);
            native.hotkey_unavailable.store(false, Ordering::Relaxed);
            if let Some(old) = old.filter(|shortcut| shortcut.id() == previous) {
                let _ = manager.unregister(old);
            }
        }
        "theme" | "tint" => {
            let mut preferences = state.preferences.lock().expect("window preferences");
            match key {
                "theme" if ["light", "dark", "system"].contains(&value) => {
                    preferences.theme = value.into()
                }
                "tint" if ["subtle", "balanced", "strong"].contains(&value) => {
                    preferences.tint = value.into()
                }
                _ => return Err("Invalid appearance setting.".into()),
            }
            drop(preferences);
            state
                .save()
                .map_err(|_| "Could not save window preferences.")?;
        }
        _ => return Err("Unknown window preference.".into()),
    }
    publish(&window);
    Ok(())
}

fn publish(window: &WebviewWindow) {
    let _ = window.emit("window-status", window_status(window.clone()));
}

fn set_material(window: &WebviewWindow, solid: bool) {
    let _ = window_vibrancy::clear_acrylic(window);
    let _ = window_vibrancy::clear_blur(window);
    let acrylic = !solid && window_vibrancy::apply_acrylic(window, Some((18, 25, 37, 125))).is_ok();
    let blur =
        !solid && !acrylic && window_vibrancy::apply_blur(window, Some((18, 25, 37, 125))).is_ok();
    window
        .state::<NativeState>()
        .glass
        .store(acrylic || blur, Ordering::Relaxed);
}

fn show(window: &WebviewWindow) -> tauri::Result<()> {
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

fn remember_and_save(window: &WebviewWindow) {
    let state = window.state::<WindowState>();
    state.remember(window);
    if state.save().is_err() {
        let _ = window.emit("window-error", "Could not save window preferences.");
    }
}

fn hide(window: &WebviewWindow) -> tauri::Result<()> {
    remember_and_save(window);
    window.hide()
}

fn toggle(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible()? && !window.is_minimized()? {
        hide(window)
    } else {
        show(window)
    }
}

fn change_topmost(window: &WebviewWindow, topmost: bool) -> Result<(), String> {
    window
        .set_always_on_top(topmost)
        .map_err(|error| error.to_string())?;
    let state = window.state::<WindowState>();
    state
        .preferences
        .lock()
        .expect("window preferences")
        .topmost = topmost;
    if let Some(menu) = window.try_state::<TrayMenu<tauri::Wry>>() {
        let _ = menu.topmost.set_checked(topmost);
    }
    publish(window);
    state
        .save()
        .map_err(|_| "Could not save window preferences.".into())
}

#[tauri::command]
fn window_action(window: WebviewWindow, action: &str) -> Result<(), String> {
    let result = match action {
        "hide" => hide(&window),
        "minimize" => {
            remember_and_save(&window);
            window.minimize()
        }
        "maximize" => {
            if window.is_maximized().map_err(|error| error.to_string())? {
                window.unmaximize()
            } else {
                remember_and_save(&window);
                window.maximize()
            }
        }
        "topmost" => return change_topmost(&window, !window_status(window.clone()).topmost),
        "solid" => {
            let state = window.state::<WindowState>();
            let solid = {
                let mut preferences = state.preferences.lock().expect("window preferences");
                preferences.solid = !preferences.solid;
                preferences.solid
            };
            set_material(&window, solid);
            publish(&window);
            return state
                .save()
                .map_err(|_| "Could not save window preferences.".into());
        }
        "reset" => {
            window
                .state::<WindowState>()
                .reset(&window)
                .map_err(|error| error.to_string())?;
            remember_and_save(&window);
            return Ok(());
        }
        #[cfg(debug_assertions)]
        "test-tray-capture" if clipboard::has_synthetic_gate() => {
            let app = window.app_handle();
            let menu = app.state::<TrayMenu<tauri::Wry>>();
            if menu.capture.text().map_err(|error| error.to_string())? != "Pause capture" {
                return Err("Unexpected native capture menu state.".into());
            }
            tray_capture(app, &window);
            if menu.capture.text().map_err(|error| error.to_string())? != "Resume capture" {
                return Err("Native capture menu did not update.".into());
            }
            return Ok(());
        }
        _ => return Err("Unknown window action.".into()),
    };
    result.map_err(|error| error.to_string())
}

struct TrayMenu<R: Runtime> {
    topmost: CheckMenuItem<R>,
    capture: MenuItem<R>,
}

fn update_capture_tray(app: &AppHandle) {
    if let (Some(service), Some(menu)) = (
        app.try_state::<clipboard::ClipboardService>(),
        app.try_state::<TrayMenu<tauri::Wry>>(),
    ) {
        let title = match service.pause_status() {
            Some(true) => "Resume capture",
            Some(false) => "Pause capture",
            None => "Enable capture…",
        };
        let _ = menu.capture.set_text(title);
    }
}

fn tray_capture(app: &AppHandle, window: &WebviewWindow) {
    let service = app.state::<clipboard::ClipboardService>();
    if service.pause_status().is_none() {
        let _ = show(window);
    } else if let Err(message) = service.toggle_pause_from_tray(app) {
        let _ = window.emit("window-error", message);
    }
}

fn setup_tray(app: &AppHandle, topmost: bool) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "toggle", "Open / Hide", true, None::<&str>)?;
    let top = CheckMenuItem::with_id(app, "topmost", "Always on Top", true, topmost, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Window Settings", true, None::<&str>)?;
    let capture = MenuItem::with_id(app, "capture", "Enable capture…", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &capture, &top, &settings, &exit])?;
    let mut tray = TrayIconBuilder::with_id("clipboard")
        .tooltip("Liquid Clipboard")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let Some(window) = app.get_webview_window("main") else {
                return;
            };
            match event.id().as_ref() {
                "toggle" => {
                    let _ = toggle(&window);
                }
                "topmost" => {
                    let _ = change_topmost(&window, !window_status(window.clone()).topmost);
                }
                "settings" => {
                    let _ = show(&window);
                    let _ = window.emit("open-window-settings", ());
                }
                "capture" => tray_capture(app, &window),
                "exit" => {
                    remember_and_save(&window);
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(window) = tray.app_handle().get_webview_window("main") {
                    let _ = toggle(&window);
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(TrayMenu {
        topmost: top,
        capture,
    });
    update_capture_tray(app);
    Ok(())
}

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            if arguments.iter().any(|arg| arg == "--autostart") {
                return;
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = show(&window);
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    // The Windows backend registers with MOD_NOREPEAT. Its sampled
                    // release event can arrive after the next physical key press.
                    if event.state == ShortcutState::Pressed
                        && app.state::<NativeState>().hotkey_id.load(Ordering::Relaxed)
                            == shortcut.id()
                    {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = toggle(&window);
                        }
                    }
                })
                .build(),
        )
        .manage(NativeState::default())
        .invoke_handler(tauri::generate_handler![
            window_status,
            window_action,
            window_preference,
            clipboard::clipboard_page,
            clipboard::clipboard_detail,
            clipboard::clipboard_copy,
            clipboard::clipboard_category,
            clipboard::clipboard_policy,
            clipboard::clipboard_item_action,
            clipboard::clipboard_clear,
            clipboard::clipboard_preferences,
            clipboard::clipboard_save_preferences
        ])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("configured main window");
            let data_directory = app.path().app_local_data_dir()?;
            let data_directory = if cfg!(debug_assertions)
                && std::env::var_os("LIQUID_CLIPBOARD_WINDOW_TEST").as_deref() == Some("1".as_ref())
            {
                data_directory.join("test-profile")
            } else {
                data_directory
            };
            let data_directory = clipboard::ClipboardService::data_directory(data_directory);
            let config_directory = app.path().app_config_dir()?;
            #[cfg(debug_assertions)]
            let config_directory = if clipboard::has_synthetic_gate() {
                data_directory.clone()
            } else {
                config_directory
            };
            let state = WindowState::load(config_directory);
            state.restore(&window)?;
            let preferences = state
                .preferences
                .lock()
                .expect("window preferences")
                .clone();
            app.manage(state);
            app.manage(clipboard::ClipboardService::start(
                app.handle(),
                &data_directory,
            )?);
            window.set_always_on_top(preferences.topmost)?;
            setup_tray(app.handle(), preferences.topmost)?;
            set_material(&window, preferences.solid);
            let shortcut = parse_hotkey(&preferences.hotkey)
                .ok()
                .filter(|shortcut| app.global_shortcut().register(*shortcut).is_ok());
            let native = app.state::<NativeState>();
            native
                .hotkey_unavailable
                .store(shortcut.is_none(), Ordering::Relaxed);
            if let Some(shortcut) = shortcut {
                native.hotkey_id.store(shortcut.id(), Ordering::Relaxed);
            }
            let observed = window.clone();
            window.on_window_event(move |event| match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = hide(&observed);
                }
                WindowEvent::Focused(false) => remember_and_save(&observed),
                _ => {}
            });
            if !std::env::args().any(|arg| arg == "--autostart") {
                show(&window)?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
}
