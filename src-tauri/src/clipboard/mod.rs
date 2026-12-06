mod crypto;
#[cfg(test)]
mod integration;
mod model;
mod privacy;
mod store;
mod windows;

use base64::{engine::general_purpose::STANDARD, Engine};
use model::{ItemSummary, Kind, StoredItem};
use privacy::{contains_secret, Privacy};
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use store::{CaptureResult, Limits, Store};
use tauri::{AppHandle, Emitter, State};
use windows::{Listener, ReadError};

struct PolicyState {
    privacy: Privacy,
    generation: u64,
    skip_sequence: u32,
}

struct Core {
    store: Mutex<Option<Store>>,
    policy: Mutex<PolicyState>,
    notice: Mutex<Option<&'static str>>,
    policy_path: PathBuf,
}

pub struct ClipboardService {
    core: Arc<Core>,
    _listener: Option<Listener>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    items: Vec<ItemSummary>,
    state: &'static str,
    consent: bool,
    notice: Option<&'static str>,
    next_offset: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    content: String,
    files: Option<Vec<String>>,
    image_url: Option<String>,
}

impl ClipboardService {
    pub fn data_directory(directory: PathBuf) -> PathBuf {
        if let Some(gate) = windows::synthetic_gate() {
            directory.join(format!("workflow-test-{gate}"))
        } else {
            directory
        }
    }

    pub fn start(app: &AppHandle, directory: &Path) -> io::Result<Self> {
        let policy_path = directory.join("capture.json");
        let privacy = Privacy::load(&policy_path);
        let store = fs::create_dir_all(directory)
            .ok()
            .and_then(|()| Store::open(&directory.join("history.sqlite3")).ok());
        let core = Arc::new(Core {
            store: Mutex::new(store),
            policy: Mutex::new(PolicyState {
                privacy,
                generation: 0,
                skip_sequence: windows::sequence(),
            }),
            notice: Mutex::new(None),
            policy_path,
        });
        let listener = match Listener::start() {
            Ok((listener, updates)) => {
                let owner = Arc::downgrade(&core);
                let app = app.clone();
                thread::Builder::new()
                    .name("clipboard-capture".into())
                    .spawn(move || {
                        let mut processed = None;
                        while updates.recv().is_ok() {
                            let Some(core) = owner.upgrade() else {
                                break;
                            };
                            if core.capture_latest(&mut processed) {
                                let _ = app.emit("clipboard-updated", ());
                            }
                        }
                    })?;
                Some(listener)
            }
            Err(_) => {
                *core.notice.lock().expect("clipboard notice") =
                    Some("Windows clipboard notifications are unavailable.");
                None
            }
        };
        Ok(Self {
            core,
            _listener: listener,
        })
    }
}

impl Core {
    fn capture_latest(&self, processed: &mut Option<u32>) -> bool {
        let (generation, skip, privacy) = {
            let policy = self.policy.lock().expect("capture policy");
            (
                policy.generation,
                policy.skip_sequence,
                policy.privacy.clone(),
            )
        };
        if !privacy.active() {
            return false;
        }
        if self.store.lock().expect("history store").is_none() {
            return false;
        }
        let mut sequence = windows::sequence();
        if sequence == 0 || sequence == skip || Some(sequence) == *processed {
            return false;
        }
        let mut outcome = windows::read(|source| privacy.excludes_source(source));
        for delay in [8, 24, 60] {
            if !matches!(outcome, Err(ReadError::Busy)) {
                break;
            }
            thread::sleep(Duration::from_millis(delay));
            sequence = windows::sequence();
            if sequence == skip || Some(sequence) == *processed {
                return false;
            }
            outcome = windows::read(|source| privacy.excludes_source(source));
        }
        let policy = self.policy.lock().expect("capture policy");
        if policy.generation != generation || !policy.privacy.active() {
            return false;
        }
        match outcome {
            Ok(snapshot) => {
                if snapshot.sequence == skip || Some(snapshot.sequence) == *processed {
                    return false;
                }
                *processed = Some(snapshot.sequence);
                let formats = snapshot.formats;
                if formats.is_empty() || contains_secret(&formats) {
                    return false;
                }
                if !formats.within_limits() {
                    return self
                        .update_notice(Some("Clipboard item exceeds the capture size limit."));
                }
                let mut store = self.store.lock().expect("history store");
                let Some(store) = store.as_mut() else {
                    return false;
                };
                let item = StoredItem {
                    formats,
                    source: snapshot.source,
                    override_kind: None,
                };
                match store.record(item, Limits::default(), store::now()) {
                    Ok(CaptureResult::Stored | CaptureResult::Duplicate) => {
                        self.update_notice(None);
                        true
                    }
                    Ok(CaptureResult::Full) => self.update_notice(Some(
                        "History storage is full. Remove items to resume saving.",
                    )),
                    Err(_) => self.update_notice(Some(
                        "Could not save clipboard history. Your existing history was retained.",
                    )),
                }
            }
            Err(ReadError::Oversized) => {
                *processed = Some(sequence);
                self.update_notice(Some("Clipboard item exceeds the capture size limit."))
            }
            Err(ReadError::Busy) => self.update_notice(Some(
                "Clipboard is busy. The next clipboard change will be retried.",
            )),
            Err(ReadError::Denied | ReadError::Invalid) => {
                *processed = Some(sequence);
                false
            }
        }
    }

    fn update_notice(&self, value: Option<&'static str>) -> bool {
        let mut notice = self.notice.lock().expect("clipboard notice");
        let changed = *notice != value;
        *notice = value;
        changed
    }

    #[cfg(test)]
    fn page(&self, offset: u32) -> HistoryPage {
        self.query(offset, "All", "")
    }

    fn query(&self, offset: u32, category: &str, term: &str) -> HistoryPage {
        let privacy = self.policy.lock().expect("capture policy").privacy.clone();
        let notice = *self.notice.lock().expect("clipboard notice");
        if privacy.private || !privacy.consent {
            return HistoryPage {
                items: Vec::new(),
                state: if privacy.private {
                    "private"
                } else if self.store.lock().expect("history store").is_none() {
                    "error"
                } else {
                    "ready"
                },
                consent: privacy.consent,
                notice,
                next_offset: None,
            };
        }
        let items = self
            .store
            .lock()
            .expect("history store")
            .as_ref()
            .and_then(|store| store.search(offset, category, term).ok());
        let privacy = &self.policy.lock().expect("capture policy").privacy;
        if privacy.private {
            return HistoryPage {
                items: Vec::new(),
                state: "private",
                consent: privacy.consent,
                notice,
                next_offset: None,
            };
        }
        match items {
            Some((items, next_offset)) => HistoryPage {
                items,
                state: if privacy.paused { "paused" } else { "ready" },
                consent: privacy.consent,
                notice,
                next_offset,
            },
            None => HistoryPage {
                items: Vec::new(),
                state: "error",
                consent: privacy.consent,
                notice,
                next_offset: None,
            },
        }
    }
}

#[tauri::command]
pub async fn clipboard_page(
    state: State<'_, ClipboardService>,
    offset: u32,
    category: String,
    query: String,
) -> Result<HistoryPage, String> {
    if query.len() > 4096
        || ![
            "All", "Pinned", "Prompt", "Terminal", "Code", "Link", "Text", "Images", "Files",
        ]
        .contains(&category.as_str())
    {
        return Err("Invalid clipboard query.".into());
    }
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.query(offset, &category, &query))
        .await
        .map_err(|_| "Could not load local clipboard history.".into())
}

fn item_for_action(core: &Core, id: i64) -> Result<StoredItem, &'static str> {
    let policy = core.policy.lock().expect("capture policy");
    if policy.privacy.private || !policy.privacy.consent {
        return Err("History is unavailable in this capture mode.");
    }
    core.store
        .lock()
        .expect("history store")
        .as_ref()
        .ok_or("Clipboard history is unavailable.")?
        .get(id)
        .map_err(|_| "Could not read clipboard item.")?
        .ok_or("Clipboard item no longer exists.")
}

#[tauri::command]
pub async fn clipboard_detail(
    state: State<'_, ClipboardService>,
    id: String,
) -> Result<Detail, String> {
    let id = id.parse::<i64>().map_err(|_| "Invalid clipboard item.")?;
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let item = item_for_action(&core, id)?;
        let image_url = item.formats.dib.and_then(|dib| {
            let info = windows::dib_info(&dib).ok()?;
            let mut bmp = Vec::with_capacity(14 + dib.len());
            bmp.extend(b"BM");
            bmp.extend(((14 + dib.len()) as u32).to_le_bytes());
            bmp.extend([0; 4]);
            bmp.extend(((14 + info.pixel_offset) as u32).to_le_bytes());
            bmp.extend(dib);
            Some(format!("data:image/bmp;base64,{}", STANDARD.encode(bmp)))
        });
        Ok(Detail {
            content: item.formats.text.unwrap_or_default(),
            files: (!item.formats.files.is_empty()).then_some(item.formats.files),
            image_url,
        })
    })
    .await
    .map_err(|_| "Could not read clipboard preview.")?
}

#[tauri::command]
pub async fn clipboard_copy(
    state: State<'_, ClipboardService>,
    id: String,
    plain: bool,
) -> Result<(), String> {
    let id = id.parse::<i64>().map_err(|_| "Invalid clipboard item.")?;
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let item = item_for_action(&core, id)?;
        windows::WriteTarget::create()
            .and_then(|writer| writer.write(item.formats, plain))
            .map_err(|_| "Could not copy clipboard item.".into())
    })
    .await
    .map_err(|_| "Could not copy clipboard item.")?
}

#[tauri::command]
pub async fn clipboard_category(
    app: AppHandle,
    state: State<'_, ClipboardService>,
    id: String,
    kind: Option<Kind>,
) -> Result<(), String> {
    let id = id.parse::<i64>().map_err(|_| "Invalid clipboard item.")?;
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let policy = core.policy.lock().expect("capture policy");
        if policy.privacy.private || !policy.privacy.consent {
            return Err("History is unavailable in this capture mode.");
        }
        core.store
            .lock()
            .expect("history store")
            .as_mut()
            .ok_or("Clipboard history is unavailable.")?
            .set_kind(id, kind)
            .map_err(|_| "Could not change clipboard category.")
    })
    .await
    .map_err(|_| "Could not change clipboard category.")??;
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}

#[tauri::command]
pub async fn clipboard_policy(
    app: AppHandle,
    state: State<'_, ClipboardService>,
    action: String,
) -> Result<(), String> {
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut policy = core.policy.lock().expect("capture policy");
        let mut next = policy.privacy.clone();
        match action.as_str() {
            "consent" => {
                next.consent = true;
                next.paused = false;
            }
            "pause" => next.paused = true,
            "resume" => {
                if !next.consent {
                    return Err("Capture requires consent first.");
                }
                next.paused = false;
            }
            "private" => next.private = true,
            "leave-private" => next.private = false,
            _ => return Err("Unknown capture setting."),
        }
        next.save(&core.policy_path)
            .map_err(|_| "Could not save capture preferences.")?;
        policy.privacy = next;
        policy.generation = policy.generation.wrapping_add(1);
        policy.skip_sequence = windows::sequence();
        Ok(())
    })
    .await
    .map_err(|_| "Could not change capture preferences.")??;
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}

#[tauri::command]
pub async fn clipboard_item_action(
    app: AppHandle,
    state: State<'_, ClipboardService>,
    id: String,
    action: String,
) -> Result<(), String> {
    let id = id.parse::<i64>().map_err(|_| "Invalid clipboard item.")?;
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let policy = core.policy.lock().expect("capture policy");
        if policy.privacy.private {
            return Err("History is hidden in private mode.");
        }
        let mut store = core.store.lock().expect("history store");
        let store = store
            .as_mut()
            .ok_or("Local clipboard history is unavailable.")?;
        match action.as_str() {
            "pin" => store.toggle_pin(id),
            "delete" => store.remove(id),
            _ => return Err("Unknown clipboard action."),
        }
        .map_err(|_| "Could not change the local clipboard item.")
    })
    .await
    .map_err(|_| "Could not change the local clipboard item.")??;
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}

#[tauri::command]
pub async fn clipboard_clear(
    app: AppHandle,
    state: State<'_, ClipboardService>,
    preserve_pins: bool,
) -> Result<(), String> {
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut store = core.store.lock().expect("history store");
        store
            .as_mut()
            .ok_or("Local clipboard history is unavailable.")?
            .clear(preserve_pins)
            .map_err(|_| "Could not clear local clipboard history.")
    })
    .await
    .map_err(|_| "Could not clear local clipboard history.")??;
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}
