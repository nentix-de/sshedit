//! Default working folder on first start.

use std::path::PathBuf;

/// The user's SSH folder (`~/.ssh` or `%USERPROFILE%\\.ssh`), if it exists.
pub fn user_ssh_dir() -> Option<PathBuf> {
    let d = dirs::home_dir()?.join(".ssh");
    d.is_dir().then_some(d)
}
