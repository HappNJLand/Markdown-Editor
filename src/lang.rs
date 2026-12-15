//! 화면 문구의 언어. 한국어와 영어를 지원한다.
//!
//! 처음에는 Windows 표시 언어를 따르고(한국어가 아니면 영어), 설정에서 바꿀 수 있다.
//! 문구는 쓰는 자리에 두 언어를 나란히 적는다: `tr("파일", "File")`, `trf!("열 수 없습니다: {e}", "Cannot open: {e}")`.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lang {
    Ko,
    En,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn get() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == Lang::En as u8 { Lang::En } else { Lang::Ko }
}

/// 지금 언어의 문구를 고른다.
pub fn tr(ko: &'static str, en: &'static str) -> &'static str {
    match get() {
        Lang::Ko => ko,
        Lang::En => en,
    }
}

/// `format!`의 두 언어판. 두 문구는 같은 인자를 같은 순서로 써야 한다.
macro_rules! trf {
    ($ko:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::lang::get() {
            $crate::lang::Lang::Ko => format!($ko $(, $arg)*),
            $crate::lang::Lang::En => format!($en $(, $arg)*),
        }
    };
}

/// 설정에서 고르는 값
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    System,
    Ko,
    En,
}

impl Choice {
    pub fn key(self) -> &'static str {
        match self {
            Choice::System => "system",
            Choice::Ko => "ko",
            Choice::En => "en",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "ko" => Choice::Ko,
            "en" => Choice::En,
            _ => Choice::System,
        }
    }

    pub fn resolve(self) -> Lang {
        match self {
            Choice::System => system(),
            Choice::Ko => Lang::Ko,
            Choice::En => Lang::En,
        }
    }
}

/// Windows 언어 ID(LANGID)로 판정한다. 주 언어가 한국어(0x12)면 한국어, 그 밖에는 모두 영어.
pub fn from_langid(id: u16) -> Lang {
    if id & 0x3ff == 0x12 { Lang::Ko } else { Lang::En }
}

/// Windows 표시 언어
#[cfg(windows)]
pub fn system() -> Lang {
    // SAFETY: 인자가 없고 실패하지 않는 Win32 호출이다.
    from_langid(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() })
}

#[cfg(not(windows))]
pub fn system() -> Lang {
    let var = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default();
    if var.to_lowercase().starts_with("ko") { Lang::Ko } else { Lang::En }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_is_picked_from_langid_and_setting() {
        assert_eq!(from_langid(0x0412), Lang::Ko); // ko-KR
        assert_eq!(from_langid(0x0409), Lang::En); // en-US
        assert_eq!(from_langid(0x0809), Lang::En); // en-GB
        assert_eq!(from_langid(0x0411), Lang::En); // ja-JP: 지원하지 않는 언어는 영어로
        assert_eq!(from_langid(0x0804), Lang::En); // zh-CN
        for c in [Choice::System, Choice::Ko, Choice::En] {
            assert_eq!(Choice::from_key(c.key()), c);
        }
        assert_eq!(Choice::from_key(""), Choice::System);
        assert_eq!(Choice::from_key("fr"), Choice::System);
        assert_eq!(Choice::Ko.resolve(), Lang::Ko);
        assert_eq!(Choice::En.resolve(), Lang::En);
    }
}
