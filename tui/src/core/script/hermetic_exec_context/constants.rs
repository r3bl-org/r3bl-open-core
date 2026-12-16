// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

pub const CURRENT_WORKING_DIR_NAME: &str = "cwd";
pub const BIN_DIR_NAME: &str = "bin";
pub const HOME_DIR_NAME: &str = "home";
pub const TMP_DIR_NAME: &str = "tmp";

pub const ENV_KEY_PATH: &str = "PATH";
pub const HERMETIC_USER_VALUE: &str = "hermetic";

#[cfg(unix)]
mod unix_constants {
    pub const XDG_CONFIG_DIR_NAME: &str = "xdg_config";
    pub const XDG_DATA_DIR_NAME: &str = "xdg_data";
    pub const XDG_CACHE_DIR_NAME: &str = "xdg_cache";
    pub const ENV_KEY_HOME: &str = "HOME";
    pub const ENV_KEY_TMPDIR: &str = "TMPDIR";
    pub const ENV_KEY_XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";
    pub const ENV_KEY_XDG_DATA_HOME: &str = "XDG_DATA_HOME";
    pub const ENV_KEY_XDG_CACHE_HOME: &str = "XDG_CACHE_HOME";
    pub const ENV_KEY_USER: &str = "USER";
    pub const ENV_KEY_LOGNAME: &str = "LOGNAME";
    pub const UNIX_SYSTEM_BIN_DIRS: [&str; 2] = ["/usr/bin", "/bin"];
}
#[cfg(unix)]
pub use unix_constants::*;

#[cfg(windows)]
mod windows_constants {
    pub const ENV_KEY_USERPROFILE: &str = "USERPROFILE";
    pub const ENV_KEY_TEMP: &str = "TEMP";
    pub const ENV_KEY_TMP: &str = "TMP";
    pub const ENV_KEY_USERNAME: &str = "USERNAME";
    pub const ENV_KEY_SYSTEM_ROOT: &str = "SystemRoot";
    pub const ENV_KEY_COMSPEC: &str = "ComSpec";
    pub const ENV_KEY_PATHEXT: &str = "PATHEXT";
    pub const WINDOWS_DEFAULT_SYSTEM_ROOT: &str = r"C:\Windows";
    pub const WINDOWS_SYSTEM32_SUBDIR: &str = "System32";
    pub const WINDOWS_CMD_EXE: &str = "cmd.exe";
    pub const WINDOWS_DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.WS;.MSC";
}
#[cfg(windows)]
pub use windows_constants::*;
