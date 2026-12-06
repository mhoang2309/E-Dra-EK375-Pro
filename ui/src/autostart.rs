//! "Start with Windows" (screen 09): a value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` that starts this exe with `--tray`, so
//! the app comes up hidden behind its tray icon at sign-in. The registry value is the only
//! record of the choice (no copy in settings.json that could disagree with it), and it is per
//! user, so no administrator rights are needed.

/// Command-line flag the Run entry passes: start hidden in the tray.
pub const TRAY_ARG: &str = "--tray";

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    type Hkey = *mut c_void;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001_usize as Hkey;
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 0x2;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "EK375KeyboardManager";

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(key: Hkey, sub: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
        fn RegSetKeyValueW(key: Hkey, sub: *const u16, value: *const u16, kind: u32, data: *const c_void, size: u32) -> i32;
        fn RegDeleteKeyValueW(key: Hkey, sub: *const u16, value: *const u16) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    /// The command the Run entry should hold for this exe.
    pub fn command() -> Option<String> {
        let exe = std::env::current_exe().ok()?;
        Some(format!("\"{}\" {}", exe.display(), super::TRAY_ARG))
    }

    /// The command stored in the Run entry, `None` when there is none.
    pub fn stored() -> Option<String> {
        let (sub, val) = (wide(RUN_KEY), wide(VALUE));
        let mut size: u32 = 0;
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) != ERROR_SUCCESS {
                return None;
            }
            let mut buf = vec![0u16; (size as usize).div_ceil(2)];
            let mut size = (buf.len() * 2) as u32;
            if RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) != ERROR_SUCCESS {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }

    pub fn set(on: bool) -> Result<(), String> {
        let (sub, val) = (wide(RUN_KEY), wide(VALUE));
        let rc = unsafe {
            if on {
                let cmd = wide(&command().ok_or("cannot find the exe path")?);
                RegSetKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(), REG_SZ, cmd.as_ptr().cast(), (cmd.len() * 2) as u32)
            } else {
                match RegDeleteKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr()) {
                    ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                    rc => rc,
                }
            }
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("registry error {rc}"))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn command() -> Option<String> {
        None
    }
    pub fn stored() -> Option<String> {
        None
    }
    pub fn set(_on: bool) -> Result<(), String> {
        Err("start with the system is only supported on Windows".into())
    }
}

/// The app is registered to start at sign-in.
pub fn enabled() -> bool {
    imp::stored().is_some()
}

/// Register or remove the start-at-sign-in entry.
pub fn set(on: bool) -> Result<(), String> {
    imp::set(on)
}

#[cfg(all(test, windows))]
mod tests {
    /// Touches the real HKCU Run key (and puts back what was there): `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn run_entry_round_trip() {
        let before = super::imp::stored();
        super::set(true).unwrap();
        assert!(super::enabled());
        assert_eq!(super::imp::stored(), super::imp::command());
        assert!(super::imp::stored().unwrap().ends_with(" --tray"));
        super::set(false).unwrap();
        assert!(!super::enabled());
        super::set(false).unwrap(); // removing a missing entry is not an error
        if before.is_some() {
            super::set(true).unwrap();
        }
    }
}

/// Called at launch: when the entry exists but points somewhere else (the exe was moved or
/// rebuilt in another folder), point it at this exe so the next sign-in still starts the app.
pub fn refresh() {
    if let (Some(stored), Some(cmd)) = (imp::stored(), imp::command()) {
        if !stored.eq_ignore_ascii_case(&cmd) {
            if let Err(e) = imp::set(true) {
                eprintln!("[autostart] cannot update the Run entry: {e}");
            }
        }
    }
}
