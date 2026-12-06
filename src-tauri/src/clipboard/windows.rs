use super::model::{Formats, BITMAP_LIMIT, FILE_BYTES_LIMIT, FILE_LIMIT, TEXT_LIMIT};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc,
};
use std::{
    io, mem, ptr, slice,
    sync::mpsc::{self, Receiver, TrySendError},
    thread,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GlobalFree, HANDLE},
    System::{
        DataExchange::*,
        LibraryLoader::GetModuleHandleW,
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
        RemoteDesktop::{
            WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
            NOTIFY_FOR_THIS_SESSION,
        },
        Threading::{
            GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::{Shell::DragQueryFileW, WindowsAndMessaging::*},
};

#[derive(Default)]
pub struct Session {
    pub locked: AtomicBool,
    pub sequence: AtomicU32,
    pub generation: AtomicU32,
}

pub const CF_UNICODETEXT: u32 = 13;
pub const CF_DIB: u32 = 8;
pub const CF_DIBV5: u32 = 17;
pub const CF_HDROP: u32 = 15;
const STOP: u32 = WM_APP + 1;

#[cfg(test)]
thread_local! {
    static FIXTURE_MARKER: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub fn require_fixture_marker(format: u32) {
    FIXTURE_MARKER.set(format);
}

pub struct Listener {
    thread_id: u32,
    thread: Option<thread::JoinHandle<()>>,
}

impl Listener {
    #[cfg(test)]
    pub fn start() -> io::Result<(Self, Receiver<()>)> {
        Self::start_impl(None, None)
    }

    pub fn start_with_session(session: Arc<Session>) -> io::Result<(Self, Receiver<()>)> {
        Self::start_impl(None, Some(session))
    }

    #[cfg(test)]
    pub fn start_on_test_desktop(desktop: usize) -> io::Result<(Self, Receiver<()>)> {
        Self::start_impl(Some(desktop), None)
    }

    fn start_impl(
        desktop: Option<usize>,
        session: Option<Arc<Session>>,
    ) -> io::Result<(Self, Receiver<()>)> {
        let (updates, receiver) = mpsc::sync_channel(1);
        let (ready, registration) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("clipboard-messages".into())
            .spawn(move || {
                // SAFETY: this thread owns the message-only window and pumps its queue.
                unsafe {
                    if let Some(desktop) = desktop {
                        if windows_sys::Win32::System::StationsAndDesktops::SetThreadDesktop(
                            desktop as _,
                        ) == 0
                        {
                            let _ = ready.send(Err(io::Error::last_os_error()));
                            return;
                        }
                    }
                    let class = windows_sys::w!("Static");
                    let instance = GetModuleHandleW(ptr::null());
                    let window = CreateWindowExW(
                        0,
                        class,
                        windows_sys::w!("Liquid Clipboard Notification Listener"),
                        0,
                        0,
                        0,
                        0,
                        0,
                        HWND_MESSAGE,
                        ptr::null_mut(),
                        instance,
                        ptr::null(),
                    );
                    if window.is_null() {
                        let _ = ready.send(Err(io::Error::last_os_error()));
                        return;
                    }
                    if AddClipboardFormatListener(window) == 0 {
                        let error = io::Error::last_os_error();
                        DestroyWindow(window);
                        let _ = ready.send(Err(error));
                        return;
                    }
                    let session_registered = session.is_some()
                        && WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) != 0;
                    if ready.send(Ok(GetCurrentThreadId())).is_ok() {
                        let mut msg: MSG = mem::zeroed();
                        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                            if msg.message == STOP {
                                break;
                            }
                            if msg.hwnd == window
                                && msg.message == WM_WTSSESSION_CHANGE
                                && session.is_some()
                            {
                                if let Some(session) = &session {
                                    match msg.wParam as u32 {
                                        WTS_SESSION_LOCK | WTS_SESSION_UNLOCK => {
                                            session.sequence.store(sequence(), Ordering::Relaxed);
                                            session.locked.store(
                                                msg.wParam as u32 == WTS_SESSION_LOCK,
                                                Ordering::Release,
                                            );
                                            session.generation.fetch_add(1, Ordering::Release);
                                            let _ = updates.try_send(());
                                        }
                                        _ => {}
                                    }
                                }
                            } else if msg.hwnd == window && msg.message == WM_CLIPBOARDUPDATE {
                                if let Err(TrySendError::Disconnected(())) = updates.try_send(()) {
                                    break;
                                }
                            } else {
                                TranslateMessage(&msg);
                                DispatchMessageW(&msg);
                            }
                        }
                    }
                    if session_registered {
                        WTSUnRegisterSessionNotification(window);
                    }
                    RemoveClipboardFormatListener(window);
                    DestroyWindow(window);
                }
            })?;
        let thread_id = registration.recv().map_err(io::Error::other)??;
        Ok((
            Self {
                thread_id,
                thread: Some(thread),
            },
            receiver,
        ))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: the listener created its queue before reporting its thread ID.
        let posted = unsafe { PostThreadMessageW(self.thread_id, STOP, 0, 0) };
        if let Some(thread) = self.thread.take() {
            if posted != 0 || thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

pub fn sequence() -> u32 {
    // SAFETY: no borrowed pointers; query the current window-station clipboard.
    unsafe { GetClipboardSequenceNumber() }
}

pub fn synthetic_gate() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("LIQUID_CLIPBOARD_SYNTHETIC_GATE")
        .ok()
        .filter(|id| {
            !id.is_empty() && id.len() <= 12 && id.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn gate_format() -> Option<u32> {
    static FORMAT: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *FORMAT.get_or_init(|| {
        let name: Vec<u16> = format!("LiquidClipboard.WorkFlow.{}", synthetic_gate()?)
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: name is a local, null-terminated UTF-16 format identifier.
        Some(unsafe { RegisterClipboardFormatW(name.as_ptr()) })
    })
}

pub enum ReadError {
    Busy,
    Denied,
    Invalid,
    Oversized,
}

pub struct Snapshot {
    pub sequence: u32,
    pub source: Option<String>,
    pub formats: Formats,
}

struct ClipboardGuard;
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: the current thread previously opened the clipboard.
        unsafe { CloseClipboard() };
    }
}

pub fn read(excluded: impl FnOnce(Option<&str>) -> bool) -> Result<Snapshot, ReadError> {
    read_impl(excluded, false)
}

#[cfg(test)]
pub fn read_own_fixture() -> Result<Snapshot, ReadError> {
    read_impl(|_| false, true)
}

fn read_impl(
    excluded: impl FnOnce(Option<&str>) -> bool,
    include_own: bool,
) -> Result<Snapshot, ReadError> {
    // SAFETY: OpenClipboard/CloseClipboard are paired on the current worker.
    // Read formats hold the clipboard locked; all data retained is copied before release.
    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return Err(ReadError::Busy);
        }
        let _guard = ClipboardGuard;
        if gate_format()
            .is_some_and(|marker| marker == 0 || IsClipboardFormatAvailable(marker) == 0)
        {
            return Err(ReadError::Denied);
        }
        if !include_own && own_marker().is_ok_and(|marker| IsClipboardFormatAvailable(marker) != 0)
        {
            return Err(ReadError::Denied);
        }
        #[cfg(test)]
        if FIXTURE_MARKER.get() != 0 && IsClipboardFormatAvailable(FIXTURE_MARKER.get()) == 0 {
            return Err(ReadError::Denied);
        }
        let exclusion = RegisterClipboardFormatW(windows_sys::w!(
            "ExcludeClipboardContentFromMonitorProcessing"
        ));
        let history = RegisterClipboardFormatW(windows_sys::w!("CanIncludeInClipboardHistory"));
        if exclusion == 0 || history == 0 || IsClipboardFormatAvailable(exclusion) != 0 {
            return Err(ReadError::Denied);
        }
        if IsClipboardFormatAvailable(history) != 0 {
            let include = with_global(GetClipboardData(history), 4096, |data| {
                let bytes = data.get(..4).ok_or(ReadError::Denied)?;
                Ok(u32::from_le_bytes(bytes.try_into().expect("four bytes")) != 0)
            })
            .unwrap_or(false);
            if !include {
                return Err(ReadError::Denied);
            }
        }
        let source = owner_executable();
        if excluded(source.as_deref()) {
            return Err(ReadError::Denied);
        }
        let mut formats = Formats::default();
        if IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 {
            formats.text = with_global(
                GetClipboardData(CF_UNICODETEXT),
                TEXT_LIMIT * 2 + 65536,
                decode_text,
            )?;
        }
        // Prefer the V5 representation when Windows provides it and fall back to a classic DIB.
        for format in [CF_DIBV5, CF_DIB] {
            if IsClipboardFormatAvailable(format) == 0 {
                continue;
            }
            match with_global(GetClipboardData(format), BITMAP_LIMIT + 65536, decode_dib) {
                Ok(dib) => {
                    formats.dib = Some(dib);
                    formats.dib_v5 = format == CF_DIBV5;
                    break;
                }
                Err(ReadError::Invalid) => {}
                Err(error) => return Err(error),
            }
        }
        if IsClipboardFormatAvailable(CF_HDROP) != 0 {
            formats.files = read_files(GetClipboardData(CF_HDROP))?;
        }
        Ok(Snapshot {
            sequence: sequence(),
            source,
            formats,
        })
    }
}

struct GlobalGuard(HANDLE);
impl Drop for GlobalGuard {
    fn drop(&mut self) {
        // SAFETY: this guard is constructed only after successful GlobalLock.
        unsafe { GlobalUnlock(self.0) };
    }
}

/// The handle must be a global allocation owned by the open clipboard on this thread.
unsafe fn with_global<T>(
    handle: HANDLE,
    limit: usize,
    decode: impl FnOnce(&[u8]) -> Result<T, ReadError>,
) -> Result<T, ReadError> {
    if handle.is_null() {
        return Err(ReadError::Invalid);
    }
    // SAFETY: supported Win32 clipboard formats return HGLOBAL values.
    unsafe {
        let size = GlobalSize(handle);
        if size == 0 {
            return Err(ReadError::Invalid);
        }
        if size > limit {
            return Err(ReadError::Oversized);
        }
        let bytes = GlobalLock(handle);
        if bytes.is_null() {
            return Err(ReadError::Invalid);
        }
        let _lock = GlobalGuard(handle);
        decode(slice::from_raw_parts(bytes.cast(), size))
    }
}

fn decode_text(bytes: &[u8]) -> Result<Option<String>, ReadError> {
    let (pairs, _) = bytes.as_chunks::<2>();
    let words = pairs.iter().copied().map(u16::from_le_bytes);
    let wide: Vec<u16> = words.take_while(|&word| word != 0).collect();
    if wide.len() == pairs.len() {
        return Err(ReadError::Invalid);
    }
    let text = String::from_utf16(&wide).map_err(|_| ReadError::Invalid)?;
    if text.len() > TEXT_LIMIT {
        return Err(ReadError::Oversized);
    }
    Ok((!text.is_empty()).then_some(text))
}

fn decode_dib(bytes: &[u8]) -> Result<Vec<u8>, ReadError> {
    let info = dib_info(bytes)?;
    Ok(bytes[..info.end].to_vec())
}

pub struct DibInfo {
    pub end: usize,
    pub pixel_offset: usize,
}

pub fn dib_info(bytes: &[u8]) -> Result<DibInfo, ReadError> {
    fn read_u32(bytes: &[u8], at: usize) -> Result<u32, ReadError> {
        let field = bytes.get(at..at + 4).ok_or(ReadError::Invalid)?;
        Ok(u32::from_le_bytes(field.try_into().expect("four bytes")))
    }
    let header = read_u32(bytes, 0)? as usize;
    if !matches!(header, 40 | 52 | 56 | 108 | 124) || header > bytes.len() {
        return Err(ReadError::Invalid);
    }
    let width = read_u32(bytes, 4)? as i32;
    let height = (read_u32(bytes, 8)? as i32).unsigned_abs() as usize;
    let planes_depth = read_u32(bytes, 12)?;
    let depth = (planes_depth >> 16) as usize;
    if width <= 0
        || height == 0
        || planes_depth & 0xffff != 1
        || !matches!(depth, 1 | 4 | 8 | 16 | 24 | 32)
    {
        return Err(ReadError::Invalid);
    }
    let compression = read_u32(bytes, 16)?;
    if compression != 0 && !(matches!(compression, 3 | 6) && matches!(depth, 16 | 32)) {
        return Err(ReadError::Invalid);
    }
    let pixels = (width as usize).saturating_mul(height);
    if pixels.saturating_mul(4) > BITMAP_LIMIT {
        return Err(ReadError::Oversized);
    }
    let stride = (width as usize * depth).div_ceil(32) * 4;
    let color_count = read_u32(bytes, 32)? as usize;
    let palette = if color_count == 0 && depth <= 8 {
        1 << depth
    } else {
        color_count
    };
    let masks = if header == 40 && compression == 3 {
        12
    } else if header == 40 && compression == 6 {
        16
    } else {
        0
    };
    let profile_end = if header == 124 {
        (read_u32(bytes, 112)? as usize).saturating_add(read_u32(bytes, 116)? as usize)
    } else {
        0
    };
    let pixel_offset = header
        .saturating_add(masks)
        .saturating_add(palette.saturating_mul(4));
    let end = pixel_offset
        .saturating_add(stride.saturating_mul(height))
        .max(profile_end);
    if end > BITMAP_LIMIT {
        return Err(ReadError::Oversized);
    }
    if end > bytes.len() {
        return Err(ReadError::Invalid);
    }
    Ok(DibInfo { end, pixel_offset })
}
pub struct WriteTarget {
    hwnd: windows_sys::Win32::Foundation::HWND,
}

impl WriteTarget {
    pub fn create() -> io::Result<Self> {
        // SAFETY: this message-only window is created and destroyed on the calling thread.
        let hwnd = unsafe {
            CreateWindowExW(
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
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { hwnd })
    }

    pub fn write(&self, formats: Formats, plain: bool) -> io::Result<()> {
        let mut chunks = Vec::new();
        if let Some(text) = formats.text {
            chunks.push(PreparedMemory::new(CF_UNICODETEXT, &wide_bytes(&text))?);
        } else if plain && !formats.files.is_empty() {
            chunks.push(PreparedMemory::new(
                CF_UNICODETEXT,
                &wide_bytes(&formats.files.join("\r\n")),
            )?);
        }
        if !plain {
            if let Some(dib) = formats.dib {
                chunks.push(PreparedMemory::new(
                    if formats.dib_v5 { CF_DIBV5 } else { CF_DIB },
                    &dib,
                )?);
            }
            if !formats.files.is_empty() {
                let mut paths = vec![0u8; 20];
                paths[..4].copy_from_slice(&20u32.to_le_bytes());
                paths[16..20].copy_from_slice(&1u32.to_le_bytes());
                for file in formats.files {
                    paths.extend(wide_bytes(&file));
                }
                paths.extend([0, 0]);
                chunks.push(PreparedMemory::new(CF_HDROP, &paths)?);
            }
        }
        if chunks.is_empty() {
            return Err(io::Error::other("No supported clipboard format"));
        }
        chunks.insert(0, PreparedMemory::new(own_marker()?, &[1])?);
        if let Some(marker) = gate_format() {
            if marker == 0 {
                return Err(io::Error::other("Synthetic format not registered"));
            }
            chunks.insert(0, PreparedMemory::new(marker, &[1])?);
        }
        #[cfg(test)]
        if FIXTURE_MARKER.get() != 0 {
            chunks.push(PreparedMemory::new(FIXTURE_MARKER.get(), &[1])?);
        }
        let mut opened = false;
        for delay in [0, 8, 24, 60] {
            if delay != 0 {
                thread::sleep(std::time::Duration::from_millis(delay));
            }
            // SAFETY: the window is owned by this calling thread.
            if unsafe { OpenClipboard(self.hwnd) } != 0 {
                opened = true;
                break;
            }
        }
        if !opened {
            return Err(io::Error::last_os_error());
        }
        let _guard = ClipboardGuard;
        // SAFETY: successful OpenClipboard above grants exclusive clipboard access.
        if unsafe { EmptyClipboard() } == 0 {
            return Err(io::Error::last_os_error());
        }
        for chunk in chunks {
            chunk.publish()?;
        }
        Ok(())
    }
}

impl Drop for WriteTarget {
    fn drop(&mut self) {
        // SAFETY: the window is owned by the creating thread.
        unsafe { DestroyWindow(self.hwnd) };
    }
}

fn wide_bytes(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn own_marker() -> io::Result<u32> {
    // SAFETY: the static string is terminated and is shared only as a format identifier.
    let marker =
        unsafe { RegisterClipboardFormatW(windows_sys::w!("LiquidClipboard.NativeWriter.v1")) };
    if marker == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(marker)
    }
}

struct PreparedMemory {
    format: u32,
    handle: HANDLE,
}

impl PreparedMemory {
    fn new(format: u32, bytes: &[u8]) -> io::Result<Self> {
        // SAFETY: an owned moveable global memory block of the requested size is locked during copying.
        unsafe {
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let memory = Self { format, handle };
            let target = GlobalLock(handle);
            if target.is_null() {
                return Err(io::Error::last_os_error());
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len());
            GlobalUnlock(handle);
            Ok(memory)
        }
    }

    fn publish(mut self) -> io::Result<()> {
        // SAFETY: the caller holds the clipboard lock. Ownership transfers only on success.
        if unsafe { SetClipboardData(self.format, self.handle) }.is_null() {
            return Err(io::Error::last_os_error());
        }
        self.handle = ptr::null_mut();
        Ok(())
    }
}

impl Drop for PreparedMemory {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: the block is owned until SetClipboardData transfers it.
            unsafe { GlobalFree(self.handle) };
        }
    }
}

/// HDROP belongs to the open clipboard and is read only while it is open.
unsafe fn read_files(handle: HANDLE) -> Result<Vec<String>, ReadError> {
    if handle.is_null() {
        return Err(ReadError::Invalid);
    }
    // SAFETY: CF_HDROP returns a global DROPFILES handle, borrowed during OpenClipboard.
    unsafe {
        let size = GlobalSize(handle);
        if size < 20 {
            return Err(ReadError::Invalid);
        }
        if size > FILE_BYTES_LIMIT * 2 + 65536 {
            return Err(ReadError::Oversized);
        }
        let count = DragQueryFileW(handle, u32::MAX, ptr::null_mut(), 0) as usize;
        if count > FILE_LIMIT {
            return Err(ReadError::Oversized);
        }
        let mut total = 0usize;
        let mut paths = Vec::with_capacity(count);
        for index in 0..count as u32 {
            let length = DragQueryFileW(handle, index, ptr::null_mut(), 0);
            if length == 0 || length > 32767 {
                return Err(ReadError::Invalid);
            }
            let mut buffer = vec![0u16; length as usize + 1];
            if DragQueryFileW(handle, index, buffer.as_mut_ptr(), length + 1) != length {
                return Err(ReadError::Invalid);
            }
            let path =
                String::from_utf16(&buffer[..length as usize]).map_err(|_| ReadError::Invalid)?;
            total += path.len();
            if total > FILE_BYTES_LIMIT {
                return Err(ReadError::Oversized);
            }
            paths.push(path);
        }
        Ok(paths)
    }
}

fn owner_executable() -> Option<String> {
    // SAFETY: process handle ownership and capacities are bounded; only the basename is retained.
    unsafe {
        let owner = GetClipboardOwner();
        if owner.is_null() {
            return None;
        }
        let mut process_id = 0;
        GetWindowThreadProcessId(owner, &mut process_id);
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
        if handle.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16(&buffer[..length as usize]).ok()?;
        path.rsplit(['\\', '/'])
            .next()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_bitmap_dimensions_and_unicode_termination() {
        let mut bitmap = vec![0u8; 44];
        bitmap[..4].copy_from_slice(&40u32.to_le_bytes());
        bitmap[4..8].copy_from_slice(&1u32.to_le_bytes());
        bitmap[8..12].copy_from_slice(&1u32.to_le_bytes());
        bitmap[12..14].copy_from_slice(&1u16.to_le_bytes());
        bitmap[14..16].copy_from_slice(&24u16.to_le_bytes());
        assert_eq!(decode_dib(&bitmap).ok().map(|bytes| bytes.len()), Some(44));
        bitmap[4..8].copy_from_slice(&10_000_000u32.to_le_bytes());
        assert!(matches!(decode_dib(&bitmap), Err(ReadError::Oversized)));
        assert_eq!(
            decode_text(&[0xBF, 0x1E, 0, 0]).ok().flatten().as_deref(),
            Some("ế")
        );
        assert!(matches!(
            decode_text(&[0x41, 0x00]),
            Err(ReadError::Invalid)
        ));
    }
}
