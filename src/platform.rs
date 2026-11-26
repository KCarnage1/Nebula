//! OS integration. Real implementations exist for Windows; other platforms get
//! inert fallbacks so the launcher UI still runs (useful for development).

use std::path::PathBuf;

pub fn logical_processors() -> u32 {
    std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1)
}

#[cfg(windows)]
mod imp {
    use crate::config::CpuPriority;
    use std::os::windows::io::AsRawHandle;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    use winreg::enums::*;
    use winreg::RegKey;

    struct Handles(Vec<isize>);
    static SINGLETON: Mutex<Handles> = Mutex::new(Handles(Vec::new()));

    pub fn set_multi_instance(enabled: bool) -> anyhow::Result<()> {
        let mut held = SINGLETON.lock().unwrap();
        if enabled && held.0.is_empty() {
            // Roblox refuses to start a second client when it can create these
            // objects first. Owning them ourselves lets every client start.
            unsafe {
                let m = CreateMutexW(None, true, w!("ROBLOX_singletonMutex"))?;
                let e = CreateEventW(None, true, false, w!("ROBLOX_singletonEvent"))?;
                held.0.push(m.0 as isize);
                held.0.push(e.0 as isize);
            }
        } else if !enabled {
            for h in held.0.drain(..) {
                unsafe {
                    let _ = CloseHandle(HANDLE(h as *mut _));
                }
            }
        }
        Ok(())
    }

    pub fn tune_process(child: &std::process::Child, priority: CpuPriority, core_limit: u32) -> anyhow::Result<()> {
        let h = HANDLE(child.as_raw_handle());
        let class = match priority {
            CpuPriority::Low => BELOW_NORMAL_PRIORITY_CLASS,
            CpuPriority::Normal => NORMAL_PRIORITY_CLASS,
            CpuPriority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            CpuPriority::High => HIGH_PRIORITY_CLASS,
        };
        unsafe {
            SetPriorityClass(h, class)?;
            let total = super::logical_processors();
            if core_limit > 0 && core_limit < total && core_limit < usize::BITS {
                let mask: usize = (1usize << core_limit) - 1;
                SetProcessAffinityMask(h, mask)?;
            }
        }
        Ok(())
    }

    pub fn wallpaper_path() -> Option<PathBuf> {
        let mut buf = [0u16; 520];
        unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                Some(buf.as_mut_ptr() as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .ok()?;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        let s = String::from_utf16_lossy(&buf[..len]);
        (!s.is_empty()).then(|| PathBuf::from(s))
    }

    pub fn system_prefers_dark() -> Option<bool> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .ok()?;
        let light: u32 = key.get_value("AppsUseLightTheme").ok()?;
        Some(light == 0)
    }

    pub fn system_accent() -> Option<[u8; 3]> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\DWM").ok()?;
        let abgr: u32 = key.get_value("AccentColor").ok()?;
        Some([(abgr & 0xFF) as u8, ((abgr >> 8) & 0xFF) as u8, ((abgr >> 16) & 0xFF) as u8])
    }

    pub fn refresh_rate() -> Option<u32> {
        let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).ok().ok()? };
        (dm.dmDisplayFrequency > 1).then_some(dm.dmDisplayFrequency)
    }

    pub fn style_title_bar(hwnd: isize, dark: bool, caption_rgb: [u8; 3]) {
        let hwnd = HWND(hwnd as *mut _);
        let dark_val: i32 = dark as i32;
        let color: u32 = caption_rgb[0] as u32 | (caption_rgb[1] as u32) << 8 | (caption_rgb[2] as u32) << 16;
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark_val as *const _ as *const _, 4);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &color as *const _ as *const _, 4);
        }
    }

    const SCHEMES: [&str; 2] = ["roblox-player", "roblox"];
    const PREV: &str = "NebulaPreviousCommand";

    pub fn register_protocol(enable: bool) -> anyhow::Result<()> {
        let exe = std::env::current_exe()?;
        let classes = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\Classes", KEY_ALL_ACCESS)?;
        for scheme in SCHEMES {
            let (root, _) = classes.create_subkey(scheme)?;
            let (cmd, _) = root.create_subkey(r"shell\open\command")?;
            let current: String = cmd.get_value("").unwrap_or_default();
            let ours = format!("\"{}\" \"%1\"", exe.display());
            if enable {
                if current != ours {
                    root.set_value(PREV, &current)?;
                }
                root.set_value("", &format!("URL: {scheme} Protocol"))?;
                root.set_value("URL Protocol", &"")?;
                cmd.set_value("", &ours)?;
            } else if current == ours {
                let prev: String = root.get_value(PREV).unwrap_or_default();
                cmd.set_value("", &prev)?;
                let _ = root.delete_value(PREV);
            }
        }
        Ok(())
    }

}

#[cfg(not(windows))]
mod imp {
    use crate::config::CpuPriority;
    use std::path::PathBuf;

    pub fn set_multi_instance(_enabled: bool) -> anyhow::Result<()> {
        Ok(())
    }
    pub fn tune_process(_c: &std::process::Child, _p: CpuPriority, _l: u32) -> anyhow::Result<()> {
        Ok(())
    }
    pub fn wallpaper_path() -> Option<PathBuf> {
        let out = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.background", "picture-uri"])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
        let s = s.strip_prefix("file://").unwrap_or(&s).to_string();
        (!s.is_empty()).then(|| PathBuf::from(s))
    }
    pub fn system_prefers_dark() -> Option<bool> {
        None
    }
    pub fn system_accent() -> Option<[u8; 3]> {
        None
    }
    pub fn refresh_rate() -> Option<u32> {
        None
    }
    pub fn style_title_bar(_hwnd: isize, _dark: bool, _rgb: [u8; 3]) {}
    pub fn register_protocol(_enable: bool) -> anyhow::Result<()> {
        anyhow::bail!("protocol registration is only available on Windows")
    }
}

pub use imp::*;

pub fn wallpaper() -> Option<PathBuf> {
    imp::wallpaper_path().filter(|p| p.exists())
}
