//! 한국어·영어 문구 선택과 KST 시각.
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub fn korean() -> bool {
    static KO: OnceLock<bool> = OnceLock::new();
    // 언어를 바꾸지 않고 영어 화면을 확인할 수 있도록 환경 변수를 먼저 본다.
    *KO.get_or_init(|| match std::env::var("MTW_LANG").as_deref() {
        Ok(l) => l == "ko",
        Err(_) => (unsafe { GetUserDefaultUILanguage() }) & 0x3FF == 0x12,
    })
}
/// Windows 표시 언어가 한국어면 앞의 문구, 아니면 영어 문구.
pub fn t(ko: &'static str, en: &'static str) -> &'static str {
    if korean() { ko } else { en }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Kst {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    /// 0 = 일요일
    pub weekday: usize,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}
pub fn kst_now() -> Kst {
    kst(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))
}
/// 유닉스 초를 KST(UTC+9, 일광 절약 시간 없음) 달력으로 바꾼다.
pub fn kst(unix: i64) -> Kst {
    let s = unix + 9 * 3600;
    let (days, sec) = (s.div_euclid(86400), s.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    Kst {
        year: yoe + era * 400 + (month <= 2) as i64,
        month: month as u32,
        day: (doy - (153 * mp + 2) / 5 + 1) as u32,
        weekday: (days + 4).rem_euclid(7) as usize,
        hour: (sec / 3600) as u32,
        minute: (sec / 60 % 60) as u32,
        second: (sec % 60) as u32,
    }
}
pub fn kst_stamp() -> String {
    let k = kst_now();
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", k.year, k.month, k.day, k.hour, k.minute, k.second)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 날짜가_바뀌는_시각을_kst로_계산한다() {
        // 2026-12-23 15:00:00 UTC = 2026-12-24 00:00:00 KST, 목요일
        let k = kst(1_798_038_000);
        assert_eq!((k.year, k.month, k.day, k.hour, k.weekday), (2026, 12, 24, 0, 4));
        let leap = kst(1_709_132_400); // 2024-02-29 00:00 KST
        assert_eq!((leap.month, leap.day), (2, 29));
    }
}
