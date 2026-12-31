//! 没选过语言时用哪种：平时是英文，看得出这台电脑是中文环境才用中文。
//! 安装程序和 OpenSync 用同一个文件，两边不会一个中文一个英文。

/// 说中文的时区。北京、香港、澳门在 Windows 里是同一个。新加坡两种都用，不算
const ZONES: [&str; 2] = ["China Standard Time", "Taipei Standard Time"];

/// Windows 的界面是中文，在哪里都用中文。
/// 界面不是中文，就要时区在中文地区，而且还有别的中文痕迹（地区格式、输入法）：
/// 只看时区的话，在上海出差的外国人打开会是看不懂的中文
fn pick(windows: bool, zone: &str, traces: bool) -> bool {
    windows || (ZONES.contains(&zone) && traces)
}

#[cfg(windows)]
pub fn chinese() -> bool {
    /// DYNAMIC_TIME_ZONE_INFORMATION。只用里面不随界面语言变的那个名字
    #[repr(C)]
    struct Zone {
        bias: i32,
        standard: [u16; 32 + 8],
        standard_bias: i32,
        daylight: [u16; 32 + 8],
        daylight_bias: i32,
        key: [u16; 128],
        off: u8,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
        fn GetUserDefaultLangID() -> u16;
        fn GetDynamicTimeZoneInformation(z: *mut Zone) -> u32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetKeyboardLayoutList(n: i32, list: *mut isize) -> i32;
    }
    // 低 10 位是哪种语言，4 是中文，简体繁体都是
    let zh = |id: u16| id & 0x3ff == 4;
    unsafe {
        let mut z: Zone = std::mem::zeroed();
        GetDynamicTimeZoneInformation(&mut z);
        let n = z.key.iter().position(|c| *c == 0).unwrap_or(z.key.len());
        let mut keys = [0isize; 32];
        let k = GetKeyboardLayoutList(keys.len() as i32, keys.as_mut_ptr()).clamp(0, 32) as usize;
        let traces = zh(GetUserDefaultLangID()) || keys[..k].iter().any(|h| zh(*h as u16));
        pick(zh(GetUserDefaultUILanguage()), &String::from_utf16_lossy(&z.key[..n]), traces)
    }
}
#[cfg(not(windows))]
pub fn chinese() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_unless_the_computer_is_chinese() {
        for (windows, zone, traces, want) in [
            (false, "Pacific Standard Time", false, false),
            (false, "", false, false),
            (true, "SE Asia Standard Time", false, true),
            (true, "China Standard Time", true, true),
            (false, "China Standard Time", true, true),
            (false, "Taipei Standard Time", true, true),
            (false, "China Standard Time", false, false),
            (false, "Pacific Standard Time", true, false),
            (false, "Singapore Standard Time", true, false),
        ] {
            assert_eq!(pick(windows, zone, traces), want, "{windows} {zone} {traces}");
        }
        // 真的问一次 Windows，不能出错
        chinese();
    }
}
