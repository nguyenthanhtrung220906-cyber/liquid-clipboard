use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{LogicalSize, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    placement: Option<Placement>,
    pub topmost: bool,
    pub solid: bool,
    pub theme: String,
    pub tint: String,
    pub hotkey: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            placement: None,
            topmost: true,
            solid: false,
            theme: "system".into(),
            tint: "balanced".into(),
            hotkey: "Alt+V".into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Placement {
    monitor: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub struct WindowState {
    path: PathBuf,
    pub preferences: Mutex<Preferences>,
}

impl WindowState {
    pub fn load(directory: PathBuf) -> Self {
        let test_profile = cfg!(debug_assertions)
            && std::env::var_os("LIQUID_CLIPBOARD_WINDOW_TEST").as_deref() == Some("1".as_ref());
        let filename = if test_profile {
            "window-test.json"
        } else {
            "window.json"
        };
        let path = directory.join(filename);
        let preferences = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            preferences: Mutex::new(preferences),
        }
    }

    pub fn save(&self) -> Result<(), Box<dyn std::error::Error>> {
        let data = serde_json::to_vec(&*self.preferences.lock().expect("window preferences"))?;
        if let Some(directory) = self.path.parent() {
            fs::create_dir_all(directory)?;
        }
        let temporary = self.path.with_extension("tmp");
        fs::write(&temporary, data)?;
        fs::rename(temporary, &self.path)?;
        Ok(())
    }

    pub fn remember(&self, window: &WebviewWindow) {
        if window.is_minimized().unwrap_or(true) || window.is_maximized().unwrap_or(true) {
            return;
        }
        let (Ok(position), Ok(size), Ok(Some(monitor))) = (
            window.outer_position(),
            window.inner_size(),
            window.current_monitor(),
        ) else {
            return;
        };
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        self.preferences
            .lock()
            .expect("window preferences")
            .placement = Some(Placement {
            monitor: monitor.name().cloned(),
            x: (f64::from(position.x) - f64::from(area.position.x)) / scale,
            y: (f64::from(position.y) - f64::from(area.position.y)) / scale,
            width: f64::from(size.width) / scale,
            height: f64::from(size.height) / scale,
        });
    }

    pub fn restore(&self, window: &WebviewWindow) -> tauri::Result<()> {
        let saved = self
            .preferences
            .lock()
            .expect("window preferences")
            .placement
            .clone();
        let monitors = window.available_monitors()?;
        if let Some(maximum) = monitors
            .iter()
            .map(|monitor| monitor.work_area().size)
            .reduce(|largest, size| {
                PhysicalSize::new(
                    largest.width.max(size.width),
                    largest.height.max(size.height),
                )
            })
        {
            window.set_max_size(Some(maximum))?;
        }
        let known_monitor = saved.as_ref().and_then(|placement| {
            monitors.iter().find(|monitor| {
                placement.monitor.is_some() && monitor.name() == placement.monitor.as_ref()
            })
        });
        if let Some(monitor) = known_monitor {
            apply_bounds(window, monitor, saved.as_ref())?;
        } else if let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) {
            apply_bounds(window, &monitor, None)?;
        }
        Ok(())
    }

    pub fn reset(&self, window: &WebviewWindow) -> tauri::Result<()> {
        window.unmaximize()?;
        self.preferences
            .lock()
            .expect("window preferences")
            .placement = None;
        self.restore(window)
    }
}

fn apply_bounds(
    window: &WebviewWindow,
    monitor: &Monitor,
    saved: Option<&Placement>,
) -> tauri::Result<()> {
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let width = scaled_dimension(
        saved.map_or(430., |b| b.width),
        280.,
        scale,
        area.size.width,
    );
    let height = scaled_dimension(
        saved.map_or(620., |b| b.height),
        300.,
        scale,
        area.size.height,
    );
    let x = offset(saved.map(|b| b.x), scale, area.size.width - width);
    let y = offset(saved.map(|b| b.y), scale, area.size.height - height);
    window.set_min_size(Some(LogicalSize::new(280., 300.)))?;
    window.set_size(PhysicalSize::new(width, height))?;
    window.set_position(PhysicalPosition::new(
        area.position.x.saturating_add(x),
        area.position.y.saturating_add(y),
    ))
}

fn scaled_dimension(value: f64, minimum: f64, scale: f64, work_area: u32) -> u32 {
    (value.max(minimum) * scale)
        .round()
        .min(f64::from(work_area)) as u32
}

fn offset(saved: Option<f64>, scale: f64, space: u32) -> i32 {
    saved
        .map_or(f64::from(space) / 2., |value| value * scale)
        .clamp(0., f64::from(space))
        .round() as i32
}

#[cfg(test)]
mod tests {
    use super::{offset, scaled_dimension};

    #[test]
    fn clamps_restored_bounds_to_monitor_after_dpi_change() {
        assert_eq!(scaled_dimension(430., 280., 1.5, 1600), 645);
        assert_eq!(scaled_dimension(950., 300., 2., 1200), 1200);
        assert_eq!(scaled_dimension(1., 280., 1.25, 1000), 350);
        assert_eq!(offset(Some(-50.), 2., 100), 0);
        assert_eq!(offset(Some(250.), 2., 100), 100);
        assert_eq!(offset(None, 2., 100), 50);
    }
}
