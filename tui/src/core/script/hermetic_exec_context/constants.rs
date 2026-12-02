// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Directory names and environment-variable constants used across OS baselines by
//! [`HermeticExecContext`].
//!
//! [`HermeticExecContext`]: super::HermeticExecContext

pub(super) const CURRENT_DIR_NAME: &str = "cwd";
pub(super) const BIN_DIR_NAME: &str = "bin";
pub(super) const HOME_DIR_NAME: &str = "home";
pub(super) const TMP_DIR_NAME: &str = "tmp";

pub(super) const ENV_KEY_PATH: &str = "PATH";
pub(super) const HERMETIC_USER_VALUE: &str = "hermetic";

#[cfg(unix)]
pub(super) const XDG_CONFIG_DIR_NAME: &str = "xdg_config";
#[cfg(unix)]
pub(super) const XDG_DATA_DIR_NAME: &str = "xdg_data";
#[cfg(unix)]
pub(super) const XDG_CACHE_DIR_NAME: &str = "xdg_cache";
#[cfg(unix)]
pub(super) const ENV_KEY_HOME: &str = "HOME";
#[cfg(unix)]
pub(super) const ENV_KEY_TMPDIR: &str = "TMPDIR";
#[cfg(unix)]
pub(super) const ENV_KEY_XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";
#[cfg(unix)]
pub(super) const ENV_KEY_XDG_DATA_HOME: &str = "XDG_DATA_HOME";
#[cfg(unix)]
pub(super) const ENV_KEY_XDG_CACHE_HOME: &str = "XDG_CACHE_HOME";
#[cfg(unix)]
pub(super) const ENV_KEY_USER: &str = "USER";
#[cfg(unix)]
pub(super) const ENV_KEY_LOGNAME: &str = "LOGNAME";
#[cfg(unix)]
pub(super) const UNIX_SYSTEM_BIN_DIRS: [&str; 2] = ["/usr/bin", "/bin"];

#[cfg(windows)]
pub(super) const ENV_KEY_USERPROFILE: &str = "USERPROFILE";
#[cfg(windows)]
pub(super) const ENV_KEY_TEMP: &str = "TEMP";
#[cfg(windows)]
pub(super) const ENV_KEY_TMP: &str = "TMP";
#[cfg(windows)]
pub(super) const ENV_KEY_USERNAME: &str = "USERNAME";
#[cfg(windows)]
pub(super) const ENV_KEY_SYSTEM_ROOT: &str = "SystemRoot";
#[cfg(windows)]
pub(super) const ENV_KEY_COMSPEC: &str = "ComSpec";
#[cfg(windows)]
pub(super) const ENV_KEY_PATHEXT: &str = "PATHEXT";
#[cfg(windows)]
pub(super) const WINDOWS_DEFAULT_SYSTEM_ROOT: &str = r"C:\Windows";
#[cfg(windows)]
pub(super) const WINDOWS_SYSTEM32_SUBDIR: &str = "System32";
#[cfg(windows)]
pub(super) const WINDOWS_CMD_EXE: &str = "cmd.exe";
#[cfg(windows)]
pub(super) const WINDOWS_DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.WS;.MSC";
