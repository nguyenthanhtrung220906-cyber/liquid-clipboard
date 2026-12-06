mod crypto;
#[cfg(test)]
mod integration;
mod model;
mod privacy;
mod store;
mod windows;

use base64::{engine::general_purpose::STANDARD, Engine};
use model::{ItemSummary, Kind, StoredItem};
use privacy::{contains_secret, Privacy, PrivacyUpdate};
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use store::{CaptureResult, Store};
use tauri::{AppHandle, Emitter, State};
use windows::{Listener, ReadError};

#[cfg(debug_assertions)]
pub fn has_synthetic_gate() -> bool {
    windows::synthetic_gate().is_some()
}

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
    session: Arc<windows::Session>,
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
    pub fn pause_status(&self) -> Option<bool> {
        let policy = self.core.policy.lock().expect("capture policy");
        policy.privacy.consent.then_some(policy.privacy.paused)
    }

    pub fn toggle_pause_from_tray(&self, app: &AppHandle) -> Result<(), &'static str> {
        let mut policy = self.core.policy.lock().expect("capture policy");
        if !policy.privacy.consent {
            return Err("Clipboard capture requires consent.");
        }
        let mut next = policy.privacy.clone();
        next.paused = !next.paused;
        next.save(&self.core.policy_path)
            .map_err(|_| "Could not save capture preferences.")?;
        policy.privacy = next;
        policy.generation = policy.generation.wrapping_add(1);
        policy.skip_sequence = windows::sequence();
        drop(policy);
        self.core.clear_search_cache();
        crate::update_capture_tray(app);
        let _ = app.emit("clipboard-updated", ());
        Ok(())
    }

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
            session: Arc::new(windows::Session::default()),
        });
        let listener = match Listener::start_with_session(core.session.clone()) {
            Ok((listener, updates)) => {
                let owner = Arc::downgrade(&core);
                let app = app.clone();
                thread::Builder::new()
                    .name("clipboard-capture".into())
                    .spawn(move || {
                        let mut processed = None;
                        let mut session_generation = 0;
                        while updates.recv().is_ok() {
                            let Some(core) = owner.upgrade() else {
                                break;
                            };
                            let current_session = core.session.generation.load(Ordering::Acquire);
                            let session_changed = current_session != session_generation;
                            session_generation = current_session;
                            if session_changed {
                                core.clear_search_cache();
                            }
                            if session_changed || core.capture_latest(&mut processed) {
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

#[tauri::command]
pub fn clipboard_preferences(state: State<'_, ClipboardService>) -> Privacy {
    state
        .core
        .policy
        .lock()
        .expect("capture policy")
        .privacy
        .clone()
}

#[tauri::command]
pub async fn clipboard_save_preferences(
    app: AppHandle,
    state: State<'_, ClipboardService>,
    update: PrivacyUpdate,
) -> Result<(), String> {
    let core = state.core.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut policy = core.policy.lock().expect("capture policy");
        let mut next = policy.privacy.clone();
        next.update(update)?;
        next.save(&core.policy_path)
            .map_err(|_| "Could not save capture preferences.")?;
        let limits = next.limits();
        policy.privacy = next;
        policy.generation = policy.generation.wrapping_add(1);
        policy.skip_sequence = windows::sequence();
        if let Some(store) = core.store.lock().expect("history store").as_mut() {
            store
                .prune(limits, store::now())
                .map_err(|_| "Preferences were saved but history could not be pruned.")?;
        }
        Ok::<(), &'static str>(())
    })
    .await
    .map_err(|_| "Could not save capture preferences.")??;
    let _ = app.emit("clipboard-updated", ());
    Ok(())
}

impl Core {
    fn clear_search_cache(&self) {
        if let Some(store) = self.store.lock().expect("history store").as_ref() {
            store.clear_cache();
        }
    }

    fn capture_latest(&self, processed: &mut Option<u32>) -> bool {
        let (generation, skip, privacy) = {
            let policy = self.policy.lock().expect("capture policy");
            (
                policy.generation,
                policy.skip_sequence,
                policy.privacy.clone(),
            )
        };
        if !privacy.active() || self.session.locked.load(Ordering::Acquire) {
            return false;
        }
        if self.store.lock().expect("history store").is_none() {
            return false;
        }
        let mut sequence = windows::sequence();
        let session_generation = self.session.generation.load(Ordering::Acquire);
        let session_skip = self.session.sequence.load(Ordering::Relaxed);
        if sequence == 0
            || sequence == skip
            || sequence == session_skip
            || Some(sequence) == *processed
        {
            return false;
        }
        let mut outcome = windows::read(|source| privacy.excludes_source(source));
        for delay in [8, 24, 60] {
            if !matches!(outcome, Err(ReadError::Busy)) {
                break;
            }
            thread::sleep(Duration::from_millis(delay));
            sequence = windows::sequence();
            if sequence == skip || sequence == session_skip || Some(sequence) == *processed {
                return false;
            }
            outcome = windows::read(|source| privacy.excludes_source(source));
        }
        let policy = self.policy.lock().expect("capture policy");
        if policy.generation != generation
            || !policy.privacy.active()
            || self.session.locked.load(Ordering::Acquire)
            || self.session.generation.load(Ordering::Acquire) != session_generation
        {
            return false;
        }
        match outcome {
            Ok(snapshot) => {
                if snapshot.sequence == skip
                    || snapshot.sequence == session_skip
                    || Some(snapshot.sequence) == *processed
                {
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
                match store.record(item, policy.privacy.limits(), store::now()) {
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
        let notice = self
            .notice
            .lock()
            .expect("clipboard notice")
            .filter(|message| {
                privacy.notifications
                    || message.starts_with("History storage")
                    || message.starts_with("Could not")
                    || message.starts_with("Windows")
            });
        let locked = self.session.locked.load(Ordering::Acquire);
        if privacy.private || locked || !privacy.consent {
            return HistoryPage {
                items: Vec::new(),
                state: if privacy.private || locked {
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
        if privacy.private || self.session.locked.load(Ordering::Acquire) {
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
    if policy.privacy.private
        || !policy.privacy.consent
        || core.session.locked.load(Ordering::Acquire)
    {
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
        drop(policy);
        core.clear_search_cache();
        Ok(())
    })
    .await
    .map_err(|_| "Could not change capture preferences.")??;
    crate::update_capture_tray(&app);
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
