//! Kyiv wall-clock time, using the time zone rules that ship with Windows.
//! All values are seconds: `utc` since the Unix epoch, `local` the same for a Kyiv clock.

use std::sync::OnceLock;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Time::{
    DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation,
    SystemTimeToTzSpecificLocalTimeEx, TzSpecificLocalTimeToSystemTimeEx,
};

pub const DAY: i64 = 86_400;

/// Days since 1970-01-01 for a Gregorian date.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

fn to_system(secs: i64) -> SYSTEMTIME {
    let (y, m, d) = civil_from_days(secs.div_euclid(DAY));
    let s = secs.rem_euclid(DAY);
    SYSTEMTIME {
        wYear: y as u16,
        wMonth: m as u16,
        wDay: d as u16,
        wHour: (s / 3600) as u16,
        wMinute: (s / 60 % 60) as u16,
        wSecond: (s % 60) as u16,
        ..Default::default()
    }
}

fn from_system(t: &SYSTEMTIME) -> i64 {
    days_from_civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * DAY
        + t.wHour as i64 * 3600
        + t.wMinute as i64 * 60
        + t.wSecond as i64
}

/// Used where Windows has no Kyiv entry: UTC+2, and UTC+3 from 01:00 UTC on the last
/// Sunday of March to 01:00 UTC on the last Sunday of October.
fn rule_offset(utc: i64) -> i64 {
    let (year, ..) = civil_from_days(utc.div_euclid(DAY));
    let last_sunday = |month| {
        let last = days_from_civil(year, month, 31);
        (last - (last + 4).rem_euclid(7)) * DAY + 3600 // 1970-01-01 was a Thursday
    };
    if (last_sunday(3)..last_sunday(10)).contains(&utc) { 3 * 3600 } else { 2 * 3600 }
}

fn kyiv() -> Option<&'static DYNAMIC_TIME_ZONE_INFORMATION> {
    static ZONE: OnceLock<Option<DYNAMIC_TIME_ZONE_INFORMATION>> = OnceLock::new();
    ZONE.get_or_init(|| {
        (0..1000).find_map(|i| {
            let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
            if unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } != 0 {
                return None;
            }
            let name = String::from_utf16_lossy(&z.TimeZoneKeyName);
            (name.split('\0').next() == Some("FLE Standard Time")).then_some(z)
        })
    })
    .as_ref()
}

pub fn to_local(utc: i64) -> i64 {
    let mut out = SYSTEMTIME::default();
    if let Some(z) = kyiv()
        && unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(z), &to_system(utc), &mut out) }.is_ok()
    {
        return from_system(&out);
    }
    utc + rule_offset(utc)
}

pub fn to_utc(local: i64) -> i64 {
    let mut out = SYSTEMTIME::default();
    if let Some(z) = kyiv()
        && unsafe { TzSpecificLocalTimeToSystemTimeEx(Some(z), &to_system(local), &mut out) }.is_ok()
    {
        return from_system(&out);
    }
    let summer = local - 3 * 3600;
    if rule_offset(summer) == 3 * 3600 { summer } else { local - 2 * 3600 }
}

pub fn utc_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// "HH:MM" for a local timestamp; midnight that ends a day is written "24:00".
pub fn hhmm(local: i64, end_of_day: bool) -> String {
    let m = local.rem_euclid(DAY) / 60;
    if m == 0 && end_of_day { "24:00".into() } else { format!("{:02}:{:02}", m / 60, m % 60) }
}

pub fn ddmm(day: i64) -> String {
    let (_, m, d) = civil_from_days(day);
    format!("{d:02}.{m:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 12, 25), 20_812);
        for d in (-1000..40_000).step_by(7) {
            let (y, m, dd) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, dd), d);
        }
    }

    #[test]
    fn own_rule_agrees_with_windows() {
        if kyiv().is_none() {
            println!("no Kyiv time zone in this Windows");
            return;
        }
        let start = days_from_civil(2026, 1, 1) * DAY;
        for utc in (start..start + 730 * DAY).step_by(3600) {
            assert_eq!(utc + rule_offset(utc), to_local(utc), "{:?}", civil_from_days(utc / DAY));
        }
    }

    #[test]
    fn clock_change_moments() {
        let march = days_from_civil(2026, 3, 29) * DAY + 3600;
        let october = days_from_civil(2026, 10, 25) * DAY + 3600;
        assert_eq!((rule_offset(march - 1), rule_offset(march)), (7200, 10_800));
        assert_eq!((rule_offset(october - 1), rule_offset(october)), (10_800, 7200));
    }

    #[test]
    fn kyiv_winter_and_summer_offsets() {
        let winter = days_from_civil(2026, 12, 25) * DAY;
        let summer = days_from_civil(2026, 7, 1) * DAY;
        assert_eq!(to_local(winter) - winter, 2 * 3600);
        assert_eq!(to_local(summer) - summer, 3 * 3600);
        assert_eq!(to_utc(to_local(winter)), winter);
        assert_eq!(to_utc(to_local(summer)), summer);
    }
}
