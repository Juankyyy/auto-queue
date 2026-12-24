//! Per-user Windows sign-in registration. The registry is the source of truth.

use std::{ffi::OsStr, io, os::windows::ffi::OsStrExt, path::Path};

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
            REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW,
            RegQueryValueExW, RegSetValueExW,
        },
    },
    core::w,
};

const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED: windows::core::PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: windows::core::PCWSTR = w!("LoLAutoQueue");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    Blocked,
    Outdated,
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn check(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status.0 as i32))
    }
}

fn read_value(path: windows::core::PCWSTR) -> io::Result<Option<(REG_VALUE_TYPE, Vec<u8>)>> {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_QUERY_VALUE, &mut key) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(status)?;
    let key = Key(key);
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0;
    let status =
        unsafe { RegQueryValueExW(key.0, NAME, None, Some(&mut kind), None, Some(&mut size)) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(status)?;
    loop {
        if size > 1024 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "startup value too large",
            ));
        }
        let mut data = vec![0; size as usize];
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                NAME,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut size),
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if status == ERROR_MORE_DATA {
            continue;
        }
        check(status)?;
        data.truncate(size as usize);
        return Ok(Some((kind, data)));
    }
}

fn classify(
    run: Option<(REG_VALUE_TYPE, Vec<u8>)>,
    approved: Option<(REG_VALUE_TYPE, Vec<u8>)>,
    expected: &[u8],
) -> State {
    let Some((kind, command)) = run else {
        return State::Off;
    };
    if kind != REG_SZ || command != expected {
        return State::Outdated;
    }
    if approved.is_some_and(|(_, data)| data.first().is_some_and(|byte| byte & 1 != 0)) {
        State::Blocked
    } else {
        State::On
    }
}

fn expected_command(profile: Option<&Path>) -> io::Result<Vec<u8>> {
    let executable = std::env::current_exe()?;
    let command = command_line(executable.as_os_str(), profile.map(Path::as_os_str))?;
    Ok(command.into_iter().flat_map(u16::to_le_bytes).collect())
}

pub fn state(profile: Option<&Path>) -> io::Result<State> {
    Ok(classify(
        read_value(RUN)?,
        read_value(APPROVED)?,
        &expected_command(profile)?,
    ))
}

fn delete_value(path: windows::core::PCWSTR) -> io::Result<()> {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_SET_VALUE, &mut key) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check(status)?;
    let key = Key(key);
    let status = unsafe { RegDeleteValueW(key.0, NAME) };
    if status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        check(status)
    }
}

pub fn set_enabled(enabled: bool, profile: Option<&Path>) -> io::Result<()> {
    if !enabled {
        return delete_value(RUN);
    }

    let bytes = expected_command(profile)?;
    let mut key = HKEY::default();
    check(unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    })?;
    let key = Key(key);
    check(unsafe { RegSetValueExW(key.0, NAME, None, REG_SZ, Some(&bytes)) })?;
    // An explicit enable in the app also clears a previous Windows disable.
    delete_value(APPROVED)
}

fn command_line(executable: &OsStr, profile: Option<&OsStr>) -> io::Result<Vec<u16>> {
    let mut command = Vec::new();
    quote(executable, &mut command)?;
    command.extend(" --start-hidden".encode_utf16());
    if let Some(profile) = profile {
        command.extend(" --profile-dir ".encode_utf16());
        quote(profile, &mut command)?;
    }
    command.push(0);
    Ok(command)
}

// Escape according to the Windows command-line argument parsing rules.
fn quote(value: &OsStr, result: &mut Vec<u16>) -> io::Result<()> {
    result.push(b'"' as u16);
    let mut slashes = 0;
    for c in value.encode_wide() {
        if c == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "path contains NUL",
            ));
        }
        if c == b'\\' as u16 {
            slashes += 1;
            continue;
        }
        let count = if c == b'"' as u16 {
            slashes * 2 + 1
        } else {
            slashes
        };
        result.extend(std::iter::repeat_n(b'\\' as u16, count));
        slashes = 0;
        result.push(c);
    }
    result.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2));
    result.push(b'"' as u16);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_paths_and_preserves_profile() {
        let command = command_line(
            OsStr::new(r"C:\Program Files\LoL\app.exe"),
            Some(OsStr::new("C:\\My Profile\\")),
        )
        .unwrap();
        assert_eq!(
            String::from_utf16(&command).unwrap(),
            "\"C:\\Program Files\\LoL\\app.exe\" --start-hidden --profile-dir \"C:\\My Profile\\\\\"\0"
        );
    }

    #[test]
    fn command_without_profile_and_embedded_quote() {
        let command = command_line(OsStr::new("C:\\a\"b.exe"), None).unwrap();
        assert_eq!(
            String::from_utf16(&command).unwrap(),
            "\"C:\\a\\\"b.exe\" --start-hidden\0"
        );
        assert!(command_line(OsStr::new("bad\0path"), None).is_err());
    }

    #[test]
    fn detects_disabled_and_outdated_entries() {
        let command = vec![65, 0, 0, 0];
        let run = Some((REG_SZ, command.clone()));
        assert_eq!(classify(None, None, &command), State::Off);
        assert_eq!(classify(run.clone(), None, &command), State::On);
        assert_eq!(
            classify(run.clone(), Some((REG_VALUE_TYPE(3), vec![3])), &command),
            State::Blocked
        );
        assert_eq!(classify(run, None, &[66, 0, 0, 0]), State::Outdated);
    }
}
