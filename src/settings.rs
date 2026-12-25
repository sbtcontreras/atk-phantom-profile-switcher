//! What the user chooses, kept in their registry (no files beside the `.exe`): whether the app
//! starts with Windows (`HKCU\…\Run`) and whether it shows the on-screen notice
//! (`HKCU\Software\PhantomSwitch`). Beside it, what the last check for a new version found.

use crate::update::Version;
use crate::{APP_ID, registry};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows keeps what was turned off in Task Manager or Settings › Apps › Startup.
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const SHOW_OVERLAY: &str = "ShowOverlay";
const UPDATE_CHECKED: &str = "UpdateChecked";
const LATEST_VERSION: &str = "LatestVersion";

/// Whether Windows starts this very `.exe` at sign-in (an entry left by a copy that was moved
/// does not count, nor one turned off in Task Manager).
pub fn starts_with_windows() -> bool {
    command().is_some_and(|command| registry::string(RUN_KEY, APP_ID).as_deref() == Some(command.as_str()))
        && registry::binary(APPROVED_KEY, APP_ID).is_none_or(|state| is_approved(&state))
}

/// Whether Windows starts an entry with this `state` in `APPROVED_KEY`: an odd first byte means
/// that it was turned off.
fn is_approved(state: &[u8]) -> bool {
    state.first().is_none_or(|flags| flags % 2 == 0)
}

pub fn set_starts_with_windows(enabled: bool) {
    if !enabled {
        registry::delete(RUN_KEY, APP_ID);
    } else if let Some(command) = command() {
        registry::set_string(RUN_KEY, APP_ID, &command);
        // Without a state, an entry is on.
        registry::delete(APPROVED_KEY, APP_ID);
    }
}

/// Whether to show the on-screen notice when switching; on until the user turns it off.
pub fn shows_overlay() -> bool {
    registry::dword(&app_key(), SHOW_OVERLAY).is_none_or(|shows| shows != 0)
}

pub fn set_shows_overlay(enabled: bool) {
    registry::set_dword(&app_key(), SHOW_OVERLAY, u32::from(enabled));
}

/// When a check for a new version last got an answer, in seconds since 1970.
pub fn update_checked() -> Option<u64> {
    registry::dword(&app_key(), UPDATE_CHECKED).map(u64::from)
}

/// The latest release that check found.
pub fn latest_version() -> Option<Version> {
    Version::parse(&registry::string(&app_key(), LATEST_VERSION)?)
}

/// A check got an answer; without a version in it, the one known stays.
pub fn set_update_checked(at: u64, latest: Option<Version>) {
    let key = app_key();
    registry::set_dword(&key, UPDATE_CHECKED, u32::try_from(at).unwrap_or(u32::MAX));
    if let Some(version) = latest {
        registry::set_string(&key, LATEST_VERSION, &version.to_string());
    }
}

/// How Windows is told to start this `.exe`.
fn command() -> Option<String> {
    std::env::current_exe().ok().map(|exe| format!("\"{}\"", exe.display()))
}

fn app_key() -> String {
    format!(r"Software\{APP_ID}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_manager_turns_an_entry_off_with_an_odd_state() {
        assert!(is_approved(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_approved(&[6, 0, 0, 0]));
        assert!(!is_approved(&[3, 0, 0, 0, 0x40, 0x2F, 0x9A, 0x11, 0x5C, 0x6D, 0xDB, 1]));
    }
}
