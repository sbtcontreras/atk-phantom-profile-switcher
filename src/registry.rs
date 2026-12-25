//! The current user's registry (`HKEY_CURRENT_USER`): reading and writing values, no admin rights
//! needed.

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_ROUTINE_FLAGS, REG_SZ,
    REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteKeyValueW, RegGetValueW, RegSetValueExW,
};

use crate::win::wide;

/// The DWORD `name` under `path`, if it is there.
pub fn dword(path: &str, name: &str) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: NUL-terminated strings; reads a DWORD into `value`, with its size.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (read == ERROR_SUCCESS).then_some(value)
}

/// The string `name` under `path`, if it is there.
pub fn string(path: &str, name: &str) -> Option<String> {
    let bytes = bytes(path, name, RRF_RT_REG_SZ)?;
    let units = bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit));
    let text: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
    Some(String::from_utf16_lossy(&text))
}

/// The binary value `name` under `path`, if it is there.
pub fn binary(path: &str, name: &str) -> Option<Vec<u8>> {
    bytes(path, name, RRF_RT_REG_BINARY)
}

/// The bytes of `name` under `path`, if it is there and of `kind`.
fn bytes(path: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (path, name) = (wide(path), wide(name));
    let read = |buffer: *mut u8, size: &mut u32| {
        // SAFETY: NUL-terminated strings, and `size` bytes of room in `buffer`; without a buffer,
        // Windows only says the size.
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                name.as_ptr(),
                kind,
                null_mut(),
                buffer.cast(),
                size,
            )
        }
    };
    let mut size = 0u32;
    if read(null_mut(), &mut size) != ERROR_SUCCESS {
        return None;
    }
    let mut bytes = vec![0u8; size as usize];
    let result = read(bytes.as_mut_ptr(), &mut size);
    bytes.truncate(size as usize);
    (result == ERROR_SUCCESS).then_some(bytes)
}

pub fn set_dword(path: &str, name: &str, value: u32) {
    set(path, name, REG_DWORD, &value.to_le_bytes());
}

pub fn set_string(path: &str, name: &str, value: &str) {
    let bytes: Vec<u8> = wide(value).iter().flat_map(|unit| unit.to_le_bytes()).collect();
    set(path, name, REG_SZ, &bytes);
}

pub fn delete(path: &str, name: &str) {
    // SAFETY: NUL-terminated strings.
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(path).as_ptr(), wide(name).as_ptr()) };
}

fn set(path: &str, name: &str, kind: REG_VALUE_TYPE, bytes: &[u8]) {
    let Some(key) = Key::create(path) else { return };
    // SAFETY: an open key, a NUL-terminated name and the value's bytes with their length.
    unsafe { RegSetValueExW(key.0, wide(name).as_ptr(), 0, kind, bytes.as_ptr(), bytes.len() as u32) };
}

/// A key opened to write to it, created if it is not there, and closed when dropped.
struct Key(HKEY);

impl Key {
    fn create(path: &str) -> Option<Key> {
        let mut key: HKEY = null_mut();
        // SAFETY: the created or opened key goes into `Key`, which closes it.
        let result = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut key,
                null_mut(),
            )
        };
        (result == ERROR_SUCCESS).then_some(Key(key))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: a key opened by `Key::create`.
        unsafe { RegCloseKey(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Registry::{REG_BINARY, RegDeleteKeyW};

    use super::*;

    /// A key of its own, deleted at the end.
    const KEY: &str = r"Software\PhantomSwitch\Tests";

    #[test]
    fn values_read_back_as_written_and_go_when_deleted() {
        set_string(KEY, "Text", r#""C:\Apps\Phantom Switch\PhantomSwitch.exe""#);
        set_dword(KEY, "Number", 7);
        assert_eq!(string(KEY, "Text").as_deref(), Some(r#""C:\Apps\Phantom Switch\PhantomSwitch.exe""#));
        assert_eq!(dword(KEY, "Number"), Some(7));
        assert_eq!(string(KEY, "Number"), None);
        assert_eq!(binary(KEY, "Number"), None);
        set(KEY, "Binary", REG_BINARY, &[3, 0, 9]);
        assert_eq!(binary(KEY, "Binary"), Some(vec![3, 0, 9]));
        delete(KEY, "Binary");
        delete(KEY, "Text");
        delete(KEY, "Number");
        assert_eq!(string(KEY, "Text"), None);
        // SAFETY: a NUL-terminated path of an empty key this test made.
        unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(KEY).as_ptr()) };
    }
}
