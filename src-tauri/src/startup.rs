use std::{
    io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, PCWSTR},
    Win32::{
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{
            FOLDERID_Startup, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
        },
    },
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: balances a successful initialization on this thread.
        unsafe { CoUninitialize() };
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

pub fn shortcut_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        if let Some(directory) = std::env::var_os("LIQUID_CLIPBOARD_TEST_STARTUP") {
            return Ok(PathBuf::from(directory).join("Liquid Clipboard.lnk"));
        }
    }
    // SAFETY: Windows allocates the current user's known-folder path via COM task memory.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DEFAULT, None)?;
        let value = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(PathBuf::from(value?).join("Liquid Clipboard.lnk"))
    }
}

pub fn enabled() -> bool {
    shortcut_path().is_ok_and(|path| path.is_file())
}

pub fn set_enabled(enabled: bool) -> Result<(), Box<dyn std::error::Error>> {
    let destination = shortcut_path()?;
    if !enabled {
        return match std::fs::remove_file(&destination) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        };
    }
    write_shortcut(&destination, &std::env::current_exe()?)
}

fn write_shortcut(destination: &Path, exe: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let target = wide(exe);
    let work = wide(
        exe.parent()
            .ok_or_else(|| io::Error::other("Missing executable directory"))?,
    );
    let temporary = destination.with_extension("tmp.lnk");
    let temporary_wide = wide(&temporary);
    // SAFETY: create the Windows Shell link only for the current executable. All strings
    // are null-terminated and live, and the COM interfaces stay in this apartment.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(target.as_ptr()))?;
        link.SetWorkingDirectory(PCWSTR(work.as_ptr()))?;
        link.SetArguments(windows::core::w!("--autostart"))?;
        let persist: IPersistFile = link.cast()?;
        persist.Save(PCWSTR(temporary_wide.as_ptr()), true)?;
    }
    std::fs::rename(&temporary, destination)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_shell_link_with_hidden_start_argument_in_temp_folder(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let link_path = directory.path().join("Synthetic Startup.lnk");
        write_shortcut(&link_path, &std::env::current_exe()?)?;
        let link_wide = wide(&link_path);
        // SAFETY: open only the test-created shortcut and read its arguments.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let _apartment = Apartment;
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let persist: IPersistFile = link.cast()?;
            persist.Load(
                PCWSTR(link_wide.as_ptr()),
                windows::Win32::System::Com::STGM_READ,
            )?;
            let mut arguments = [0u16; 64];
            link.GetArguments(&mut arguments)?;
            let end = arguments
                .iter()
                .position(|&word| word == 0)
                .unwrap_or(arguments.len());
            assert_eq!(String::from_utf16(&arguments[..end])?, "--autostart");
        }
        Ok(())
    }
}
