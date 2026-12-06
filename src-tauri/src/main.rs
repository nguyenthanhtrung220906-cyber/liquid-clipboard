#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod window_state;

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, WebviewWindow, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use window_state::WindowState;

#[derive(Default)]
struct NativeState {
    hotkey_unavailable: AtomicBool,
    glass: AtomicBool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct WindowStatus {
    topmost: bool,
    glass: bool,
    hotkey_unavailable: bool,
}

#[tauri::command]
fn window_status(window: WebviewWindow) -> WindowStatus {
    let native = window.state::<NativeState>();
    let state = window.state::<WindowState>();
    let topmost = state
        .preferences
        .lock()
        .expect("window preferences")
        .topmost;
    WindowStatus {
        topmost,
        glass: native.glass.load(Ordering::Relaxed),
        hotkey_unavailable: native.hotkey_unavailable.load(Ordering::Relaxed),
    }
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
        _ => return Err("Unknown window action.".into()),
    };
    result.map_err(|error| error.to_string())
}

struct TrayMenu<R: Runtime> {
    topmost: CheckMenuItem<R>,
}

fn setup_tray(app: &AppHandle, topmost: bool) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "toggle", "Open / Hide", true, None::<&str>)?;
    let top = CheckMenuItem::with_id(app, "topmost", "Always on Top", true, topmost, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Window Settings", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &top, &settings, &exit])?;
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
    app.manage(TrayMenu { topmost: top });
    Ok(())
}

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = show(&window);
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    // The Windows backend registers with MOD_NOREPEAT. Its sampled
                    // release event can arrive after the next physical key press.
                    if event.state == ShortcutState::Pressed {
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
            clipboard::clipboard_page,
            clipboard::clipboard_detail,
            clipboard::clipboard_copy,
            clipboard::clipboard_category,
            clipboard::clipboard_policy,
            clipboard::clipboard_item_action,
            clipboard::clipboard_clear
        ])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("configured main window");
            let state = WindowState::load(app.path().app_config_dir()?);
            state.restore(&window)?;
            let preferences = state
                .preferences
                .lock()
                .expect("window preferences")
                .clone();
            app.manage(state);
            let data_directory = app.path().app_local_data_dir()?;
            let data_directory = if cfg!(debug_assertions)
                && std::env::var_os("LIQUID_CLIPBOARD_WINDOW_TEST").as_deref() == Some("1".as_ref())
            {
                data_directory.join("test-profile")
            } else {
                data_directory
            };
            let data_directory = clipboard::ClipboardService::data_directory(data_directory);
            app.manage(clipboard::ClipboardService::start(
                app.handle(),
                &data_directory,
            )?);
            window.set_always_on_top(preferences.topmost)?;
            setup_tray(app.handle(), preferences.topmost)?;
            set_material(&window, preferences.solid);
            app.state::<NativeState>().hotkey_unavailable.store(
                app.global_shortcut().register("Alt+V").is_err(),
                Ordering::Relaxed,
            );
            let observed = window.clone();
            window.on_window_event(move |event| match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = hide(&observed);
                }
                WindowEvent::Focused(false) => remember_and_save(&observed),
                _ => {}
            });
            show(&window)?;
            Ok(())
        })
        .run(tauri::generate_context!())
}
