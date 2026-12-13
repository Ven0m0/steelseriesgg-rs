//! The few `HKEY_CURRENT_USER` reads and writes the settings page needs (Windows only). Every `unsafe` call lives here.

use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn check(code: u32) -> io::Result<()> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        // Win32 error codes fit an `i32` as `from_raw_os_error` expects them.
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

/// An open key under `HKEY_CURRENT_USER`, closed on drop.
struct Key(HKEY);

impl Key {
    fn open(subkey: &str, access: REG_SAM_FLAGS) -> io::Result<Self> {
        let subkey = wide(subkey);
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: `subkey` is NUL-terminated and outlives the call; `key` is a valid out pointer.
        check(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut key) })?;
        Ok(Self(key))
    }

    fn create(subkey: &str) -> io::Result<Self> {
        let subkey = wide(subkey);
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: `subkey` is NUL-terminated and outlives the call; the class, security attributes and disposition
        // arguments are documented as optional null pointers; `key` is a valid out pointer.
        check(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                ptr::null(),
                &mut key,
                ptr::null_mut(),
            )
        })?;
        Ok(Self(key))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an open key handle that only this value owns, closed exactly once here.
        unsafe { RegCloseKey(self.0) };
    }
}

/// A `REG_DWORD` value, or `None` when the key or value is missing or has another type.
pub(super) fn read_dword(subkey: &str, name: &str) -> Option<u32> {
    let key = Key::open(subkey, KEY_QUERY_VALUE).ok()?;
    let name = wide(name);
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let mut kind = 0;
    // SAFETY: `name` is NUL-terminated and outlives the call; `data` points to `size` writable bytes (`value`);
    // `kind` and `size` are valid out pointers; `key` is open until the end of this function.
    let code = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            ptr::null(),
            &mut kind,
            ptr::from_mut(&mut value).cast::<u8>(),
            &mut size,
        )
    };
    (code == ERROR_SUCCESS && kind == REG_DWORD && size as usize == size_of::<u32>()).then_some(value)
}

/// Whether the value exists, of any type.
pub(super) fn value_exists(subkey: &str, name: &str) -> bool {
    let Ok(key) = Key::open(subkey, KEY_QUERY_VALUE) else {
        return false;
    };
    let name = wide(name);
    // SAFETY: `name` is NUL-terminated and outlives the call; the type, data and size arguments are documented as
    // optional null pointers; `key` is open until the end of this function.
    let code = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    code == ERROR_SUCCESS
}

/// Write a `REG_SZ` value, creating the key when missing.
pub(super) fn write_string(subkey: &str, name: &str, value: &str) -> io::Result<()> {
    let key = Key::create(subkey)?;
    let name = wide(name);
    let data = wide(value);
    let bytes =
        u32::try_from(data.len() * size_of::<u16>()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: `name` is NUL-terminated; `data` holds `bytes` readable bytes including its terminating NUL, as
    // `REG_SZ` requires; both outlive the call; `key` is open until the end of this function.
    check(unsafe { RegSetValueExW(key.0, name.as_ptr(), 0, REG_SZ, data.as_ptr().cast::<u8>(), bytes) })
}

/// Delete a value; a missing key or value is not an error.
pub(super) fn delete_value(subkey: &str, name: &str) -> io::Result<()> {
    let key = match Key::open(subkey, KEY_SET_VALUE) {
        Ok(key) => key,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let name = wide(name);
    // SAFETY: `name` is NUL-terminated and outlives the call; `key` is open until the end of this function.
    let code = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
    if code == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        check(code)
    }
}
