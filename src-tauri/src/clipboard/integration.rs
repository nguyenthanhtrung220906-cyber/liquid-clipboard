use super::*;
use std::{mem, ptr};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HANDLE},
    System::{
        DataExchange::*,
        LibraryLoader::GetModuleHandleW,
        Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
        StationsAndDesktops::*,
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::*,
};

struct IsolatedStation {
    previous: HWINSTA,
    previous_desktop: HDESK,
    station: HWINSTA,
    desktop: HDESK,
}

impl IsolatedStation {
    fn create() -> io::Result<Self> {
        // SAFETY: run this entry point alone in its own test process; it modifies
        // only that process's window station, never the interactive clipboard.
        unsafe {
            let previous = GetProcessWindowStation();
            let previous_desktop = GetThreadDesktop(GetCurrentThreadId());
            let name: Vec<u16> = format!("LiquidClipboardTest-{}", std::process::id())
                .encode_utf16()
                .chain([0])
                .collect();
            let station = CreateWindowStationW(
                name.as_ptr(),
                CWF_CREATE_ONLY,
                WINSTA_ALL_ACCESS as _,
                ptr::null(),
            );
            if station.is_null() {
                return Err(io::Error::other(format!(
                    "Could not create a unique isolated window station: {}",
                    io::Error::last_os_error()
                )));
            }
            let mut isolated = Self {
                previous,
                previous_desktop,
                station,
                desktop: ptr::null_mut(),
            };
            let mut flags: USEROBJECTFLAGS = mem::zeroed();
            if station == previous
                || GetUserObjectInformationW(
                    station,
                    UOI_FLAGS,
                    (&mut flags as *mut USEROBJECTFLAGS).cast(),
                    mem::size_of::<USEROBJECTFLAGS>() as u32,
                    ptr::null_mut(),
                ) == 0
                || flags.dwFlags & WSF_VISIBLE as u32 != 0
            {
                return Err(io::Error::other("Could not prove test clipboard isolation"));
            }
            if SetProcessWindowStation(station) == 0 {
                return Err(io::Error::other(format!(
                    "Could not assign the private window station to the test process: {}",
                    io::Error::last_os_error()
                )));
            }
            isolated.desktop = CreateDesktopW(
                windows_sys::w!("Default"),
                ptr::null(),
                ptr::null(),
                0,
                DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
                ptr::null(),
            );
            if isolated.desktop.is_null() || SetThreadDesktop(isolated.desktop) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(isolated)
        }
    }
}

impl Drop for IsolatedStation {
    fn drop(&mut self) {
        // SAFETY: handles belong to the test process; listener and HWND are already stopped.
        unsafe {
            SetProcessWindowStation(self.previous);
            if !self.previous_desktop.is_null() {
                SetThreadDesktop(self.previous_desktop);
            }
            if !self.desktop.is_null() {
                CloseDesktop(self.desktop);
            }
            CloseWindowStation(self.station);
        }
    }
}

struct Writer(windows_sys::Win32::Foundation::HWND, u32);

impl Writer {
    fn create(marker: u32) -> io::Result<Self> {
        // SAFETY: the test has either its own station or explicit permission.
        unsafe {
            let window = CreateWindowExW(
                0,
                windows_sys::w!("Static"),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            );
            if window.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(window, marker))
        }
    }

    fn write(&self, formats: &[(u32, Vec<u8>)], marker: u32) -> io::Result<()> {
        // SAFETY: write only synthetic data, using the owning test HWND.
        unsafe {
            let mut opened = false;
            for delay in [0, 8, 24, 60] {
                if delay != 0 {
                    thread::sleep(Duration::from_millis(delay));
                }
                if OpenClipboard(self.0) != 0 {
                    opened = true;
                    break;
                }
            }
            if !opened {
                return Err(io::Error::other(format!(
                    "Could not open clipboard for marked fixture: {}",
                    io::Error::last_os_error()
                )));
            }
            let result = (|| {
                if EmptyClipboard() == 0 {
                    return Err(io::Error::other(format!(
                        "Could not empty clipboard for marked fixture: {}",
                        io::Error::last_os_error()
                    )));
                }
                let marker_data = (marker, vec![1u8]);
                for (format, bytes) in formats.iter().chain([&marker_data]) {
                    let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
                    if memory.is_null() {
                        return Err(io::Error::other(format!(
                            "Could not publish a marked fixture format: {}",
                            io::Error::last_os_error()
                        )));
                    }
                    let target = GlobalLock(memory);
                    if target.is_null() {
                        GlobalFree(memory);
                        return Err(io::Error::last_os_error());
                    }
                    ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len());
                    GlobalUnlock(memory);
                    if SetClipboardData(*format, memory as HANDLE).is_null() {
                        GlobalFree(memory);
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            })();
            CloseClipboard();
            result
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // SAFETY: the lock guards the marker check and empty operation together.
        unsafe {
            for delay in [0, 8, 24, 60] {
                if delay != 0 {
                    thread::sleep(Duration::from_millis(delay));
                }
                if OpenClipboard(self.0) != 0 {
                    if IsClipboardFormatAvailable(self.1) != 0 {
                        EmptyClipboard();
                    }
                    CloseClipboard();
                    break;
                }
            }
            DestroyWindow(self.0);
        }
    }
}

fn unicode(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn item(value: &str) -> (u32, Vec<u8>) {
    (windows::CF_UNICODETEXT, unicode(value))
}

#[test]
#[ignore = "explicit performance fixture, no system clipboard access"]
fn seed_synthetic_performance_database() -> store::StoreResult<()> {
    let base = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::other("Missing local app data"))?;
    let release = std::env::var("LIQUID_CLIPBOARD_RELEASE_PERF").as_deref() == Ok("1");
    let directory = if release {
        PathBuf::from(base).join("local.liquid-clipboard.perf")
    } else {
        let gate = windows::synthetic_gate()
            .ok_or_else(|| io::Error::other("Missing benchmark profile identifier"))?;
        PathBuf::from(base)
            .join("local.liquid-clipboard.desktop")
            .join("test-profile")
            .join(format!("workflow-test-{gate}"))
    };
    fs::create_dir_all(directory.parent().expect("test profile parent"))?;
    fs::create_dir(&directory)?;
    let mut store = Store::open(&directory.join("history.sqlite3"))?;
    Privacy {
        consent: true,
        paused: release,
        ..Privacy::default()
    }
    .save(&directory.join("capture.json"))?;
    let timestamp = store::now() - 1_000;
    let mut bitmap = vec![74u8; 40 + 512 * 512 * 4];
    bitmap[..40].fill(0);
    bitmap[..4].copy_from_slice(&40u32.to_le_bytes());
    bitmap[4..8].copy_from_slice(&512u32.to_le_bytes());
    bitmap[8..12].copy_from_slice(&512u32.to_le_bytes());
    bitmap[12..14].copy_from_slice(&1u16.to_le_bytes());
    bitmap[14..16].copy_from_slice(&32u16.to_le_bytes());
    for index in 0..1_000 {
        let (text, dib) = match index {
            0 => (
                format!("Rare ALPACA fixture {}", "Synthetic detail ".repeat(32_768)),
                None,
            ),
            1 => (String::from("Rare ORCHID fixture"), None),
            998 => (
                String::from("Synthetic benchmark bitmap"),
                Some(std::mem::take(&mut bitmap)),
            ),
            _ => (
                format!(
                    "Synthetic benchmark row {index} category {} ${}",
                    index % 8,
                    index % 4
                ),
                None,
            ),
        };
        store.record(
            StoredItem {
                formats: model::Formats {
                    text: Some(text),
                    dib,
                    ..model::Formats::default()
                },
                source: Some("Benchmark.exe".into()),
                override_kind: None,
            },
            store::Limits::default(),
            timestamp + index,
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "run explicitly in its own test process: switches its window station for clipboard isolation"]
fn isolated_station_clipboard_capture() -> store::StoreResult<()> {
    let station = IsolatedStation::create()?;
    let (listener, updates) = Listener::start_on_test_desktop(station.desktop as usize)?;
    test_capture(listener, updates)
}

#[test]
#[ignore = "requires explicit approval to replace the current clipboard with synthetic fixtures"]
fn approved_interactive_clipboard_capture() -> store::StoreResult<()> {
    if std::env::var("LIQUID_CLIPBOARD_APPROVED_SYNTHETIC_TEST").as_deref() != Ok("confirmed") {
        return Err(
            io::Error::other("Explicit clipboard replacement authorization is required.").into(),
        );
    }
    let (listener, updates) = Listener::start()?;
    test_capture(listener, updates)
}

fn test_capture(
    listener: Listener,
    updates: std::sync::mpsc::Receiver<()>,
) -> store::StoreResult<()> {
    let marker_name: Vec<u16> = format!("LiquidClipboardFixture-{}", std::process::id())
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: this uniquely names the private test marker and never reads the clipboard.
    let marker = unsafe { RegisterClipboardFormatW(marker_name.as_ptr()) };
    assert_ne!(marker, 0);
    let writer = Writer::create(marker)?;
    windows::require_fixture_marker(marker);
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("history.sqlite3");
    let core = Core {
        store: Mutex::new(Some(Store::open(&path)?)),
        policy: Mutex::new(PolicyState {
            privacy: Privacy::default(),
            generation: 0,
            skip_sequence: windows::sequence(),
        }),
        notice: Mutex::new(None),
        session: Arc::new(windows::Session::default()),
        policy_path: directory.path().join("policy.json"),
    };
    let mut processed = None;
    let mut send = |formats: &[(u32, Vec<u8>)]| -> store::StoreResult<()> {
        while updates.try_recv().is_ok() {}
        writer.write(formats, marker)?;
        updates.recv_timeout(Duration::from_secs(3))?;
        core.capture_latest(&mut processed);
        Ok(())
    };
    send(&[item("Before synthetic consent")])?;
    assert!(core.page(0).items.is_empty());
    {
        let mut policy = core.policy.lock().unwrap();
        policy.privacy.consent = true;
        policy.skip_sequence = windows::sequence();
        policy.generation += 1;
    }
    let text = "Tiếng Việt – nội dung kiểm thử\nSynthetic second line";
    send(&[item(text)])?;
    send(&[item(text)])?;
    assert_eq!(core.page(0).items.len(), 1);
    assert_eq!(core.page(0).items[0].content, text);
    let mut dib = vec![0u8; 44];
    dib[..4].copy_from_slice(&40u32.to_le_bytes());
    dib[4..8].copy_from_slice(&1u32.to_le_bytes());
    dib[8..12].copy_from_slice(&1u32.to_le_bytes());
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&24u16.to_le_bytes());
    dib[40..43].copy_from_slice(&[34, 86, 188]);
    send(&[
        (windows::CF_DIB, dib),
        item("Synthetic bitmap companion text"),
    ])?;
    let mut drop_files = vec![0u8; 20];
    drop_files[..4].copy_from_slice(&20u32.to_le_bytes());
    drop_files[16..20].copy_from_slice(&1u32.to_le_bytes());
    drop_files.extend(unicode("C:\\Synthetic\\fixture.txt"));
    drop_files.extend([0, 0]);
    send(&[(windows::CF_HDROP, drop_files)])?;
    {
        use super::model::Kind;
        let rows = core.page(0).items;
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().any(|row| row.kind == Kind::Images));
        let file = rows
            .iter()
            .find(|row| row.kind == Kind::Files)
            .expect("file capture");
        let store = core.store.lock().unwrap();
        let capture = store
            .as_ref()
            .unwrap()
            .get(file.id.parse()?)?
            .expect("stored files");
        assert_eq!(capture.formats.files, ["C:\\Synthetic\\fixture.txt"]);
    }
    // SAFETY: registration creates format IDs without opening the clipboard.
    let history_marker =
        unsafe { RegisterClipboardFormatW(windows_sys::w!("CanIncludeInClipboardHistory")) };
    let excluded_marker = unsafe {
        RegisterClipboardFormatW(windows_sys::w!(
            "ExcludeClipboardContentFromMonitorProcessing"
        ))
    };
    assert!(history_marker != 0 && excluded_marker != 0);
    send(&[
        item("Must skip history marker"),
        (history_marker, 0u32.to_le_bytes().to_vec()),
    ])?;
    send(&[
        item("Must skip monitor exclusion"),
        (excluded_marker, 1u32.to_le_bytes().to_vec()),
    ])?;
    send(&[item("api_key = SYNTHETIC_SECRET_TEST_28401")])?;
    assert_eq!(core.page(0).items.len(), 3);
    core.policy.lock().unwrap().privacy.paused = true;
    send(&[item("Must skip while paused")])?;
    assert_eq!(core.page(0).items.len(), 3);
    core.policy.lock().unwrap().privacy.paused = false;
    send(&[item("Capture after resume")])?;
    assert_eq!(core.page(0).items.len(), 4);
    while updates.try_recv().is_ok() {}
    writer.write(&[item("Synthetic retry after busy clipboard")], marker)?;
    updates.recv_timeout(Duration::from_secs(3))?;
    // SAFETY: capture the desktop of this test thread for the temporary lock holder.
    let desktop = unsafe { GetThreadDesktop(GetCurrentThreadId()) } as usize;
    thread::scope(|scope| -> store::StoreResult<()> {
        let (locked, acquired) = std::sync::mpsc::sync_channel(1);
        let holder = scope.spawn(move || {
            // SAFETY: the helper is confined to the current test desktop and
            // opens the clipboard briefly without reading or writing its contents.
            unsafe {
                let opened =
                    SetThreadDesktop(desktop as _) != 0 && OpenClipboard(ptr::null_mut()) != 0;
                let _ = locked.send(opened);
                if opened {
                    thread::sleep(Duration::from_millis(42));
                    CloseClipboard();
                }
            }
        });
        assert!(acquired.recv_timeout(Duration::from_secs(3))?);
        assert!(core.capture_latest(&mut processed));
        holder.join().expect("clipboard holder");
        Ok(())
    })?;
    assert_eq!(core.page(0).items.len(), 5);
    while updates.try_recv().is_ok() {}
    writer.write(
        &[item("Synthetic rapid intermediate clipboard event")],
        marker,
    )?;
    writer.write(&[item("Synthetic rapid final clipboard event")], marker)?;
    updates.recv_timeout(Duration::from_secs(3))?;
    assert!(core.capture_latest(&mut processed));
    assert_eq!(
        core.page(0).items[0].content,
        "Synthetic rapid final clipboard event"
    );
    assert_eq!(core.page(0).items.len(), 6);
    let text_row = core
        .page(0)
        .items
        .into_iter()
        .find(|row| row.content == text)
        .expect("text row");
    {
        let store = core.store.lock().unwrap();
        let store = store.as_ref().unwrap();
        assert_eq!(store.search(0, "Text", "nội dung")?.0.len(), 1);
    }
    for kind in [model::Kind::Text, model::Kind::Images, model::Kind::Files] {
        let row = if kind == model::Kind::Text {
            text_row.id.clone()
        } else {
            core.page(0)
                .items
                .into_iter()
                .find(|row| row.kind == kind)
                .expect("roundtrip row")
                .id
        };
        let stored = core
            .store
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .get(row.parse()?)?
            .unwrap();
        while updates.try_recv().is_ok() {}
        let target = windows::WriteTarget::create()?;
        target.write(stored.formats, false)?;
        updates.recv_timeout(Duration::from_secs(3))?;
        assert!(
            !core.capture_latest(&mut processed),
            "own write must not append to history"
        );
        let current = windows::read_own_fixture()
            .map_err(|_| io::Error::other("Native roundtrip read failed"))?;
        let expected = core
            .store
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .get(row.parse()?)?
            .unwrap();
        assert_eq!(current.formats, expected.formats);
    }
    {
        let mut guard = core.store.lock().unwrap();
        let store = guard.as_mut().unwrap();
        let id = text_row.id.parse()?;
        store.set_kind(id, Some(model::Kind::Prompt))?;
        store.toggle_pin(id)?;
        assert_eq!(store.search(0, "Prompt", "nội dung")?.0.len(), 1);
        assert_eq!(store.search(0, "Pinned", "nội dung")?.0.len(), 1);
        store.remove(id)?;
        assert!(store.get(id)?.is_none());
    }
    drop(listener);
    drop(core);
    assert_eq!(Store::open(&path)?.list(10, 0)?.len(), 5);
    Ok(())
}
