use std::{io, ptr, slice};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};
use zeroize::{Zeroize, Zeroizing};

pub fn protect(data: &[u8]) -> io::Result<Vec<u8>> {
    dpapi(data, true).map(|mut protected| std::mem::take(&mut *protected))
}

pub fn unprotect(data: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    dpapi(data, false)
}

fn dpapi(data: &[u8], encrypt: bool) -> io::Result<Zeroizing<Vec<u8>>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).map_err(io::Error::other)?,
        // DPAPI reads the input blob. The Win32 declaration predates const pointer fields.
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: all pointers describe local buffers or omitted optional parameters.
    // DPAPI allocates output with LocalAlloc; it remains valid until LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = if output.cbData == 0 {
            Vec::new()
        } else {
            let bytes = slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let result = bytes.to_vec();
            bytes.zeroize();
            result
        };
        LocalFree(output.pbData.cast());
        Ok(Zeroizing::new(result))
    }
}
