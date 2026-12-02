// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

pub const CURRENT_WORKING_DIR_NAME: &str = "cwd";
pub const BIN_DIR_NAME: &str = "bin";
pub const HOME_DIR_NAME: &str = "home";
pub const TMP_DIR_NAME: &str = "tmp";

pub const ENV_KEY_PATH: &str = "PATH";
pub const HERMETIC_USER_VALUE: &str = "hermetic";

#[cfg(unix)]
pub const XDG_CONFIG_DIR_NAME: &str = "xdg_config";
#[cfg(unix)]
pub const XDG_DATA_DIR_NAME: &str = "xdg_data";
#[cfg(unix)]
pub const XDG_CACHE_DIR_NAME: &str = "xdg_cache";
#[cfg(unix)]
pub const ENV_KEY_HOME: &str = "HOME";
#[cfg(unix)]
pub const ENV_KEY_TMPDIR: &str = "TMPDIR";
#[cfg(unix)]
pub const ENV_KEY_XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";
#[cfg(unix)]
pub const ENV_KEY_XDG_DATA_HOME: &str = "XDG_DATA_HOME";
#[cfg(unix)]
pub const ENV_KEY_XDG_CACHE_HOME: &str = "XDG_CACHE_HOME";
#[cfg(unix)]
pub const ENV_KEY_USER: &str = "USER";
#[cfg(unix)]
pub const ENV_KEY_LOGNAME: &str = "LOGNAME";
#[cfg(unix)]
pub const UNIX_SYSTEM_BIN_DIRS: [&str; 2] = ["/usr/bin", "/bin"];

#[cfg(windows)]
pub const ENV_KEY_USERPROFILE: &str = "USERPROFILE";
#[cfg(windows)]
pub const ENV_KEY_TEMP: &str = "TEMP";
#[cfg(windows)]
pub const ENV_KEY_TMP: &str = "TMP";
#[cfg(windows)]
pub const ENV_KEY_USERNAME: &str = "USERNAME";
#[cfg(windows)]
pub const ENV_KEY_SYSTEM_ROOT: &str = "SystemRoot";
#[cfg(windows)]
pub const ENV_KEY_COMSPEC: &str = "ComSpec";
#[cfg(windows)]
pub const ENV_KEY_PATHEXT: &str = "PATHEXT";
#[cfg(windows)]
pub const WINDOWS_DEFAULT_SYSTEM_ROOT: &str = r"C:\Windows";
#[cfg(windows)]
pub const WINDOWS_SYSTEM32_SUBDIR: &str = "System32";
#[cfg(windows)]
pub const WINDOWS_CMD_EXE: &str = "cmd.exe";
#[cfg(windows)]
pub const WINDOWS_DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.WS;.MSC";
