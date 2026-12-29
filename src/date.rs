//! 本地日历日工具（date-only，`YYYY-MM-DD`）：解析/校验、天数差、按月推进（月底夹取 + 锚定日不漂移）。
//! 全部用整数天数运算（Howard Hinnant civil/days 算法），不涉时区与时分秒。

/// 解析并校验 `YYYY-MM-DD`（严格 10 字符，公历合法日期）。
pub fn parse(s: &str) -> Option<(i32, u32, u32)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
        return None;
    }
    Some((y, m, d))
}

pub fn is_valid(s: &str) -> bool {
    parse(s).is_some()
}

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// 公历日期 → 自 1970-01-01 起的天数（可为负）。
pub fn to_days(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m as i64 - 3 } else { m as i64 + 9 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// 自 1970-01-01 起的天数 → 公历日期。
pub fn from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m, d)
}

pub fn fmt(y: i32, m: u32, d: u32) -> String {
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// `a` 到 `b` 的天数差（b - a）。日期须为 `YYYY-MM-DD`。
pub fn diff(a: &str, b: &str) -> Option<i64> {
    let (ay, am, ad) = parse(a)?;
    let (by, bm, bd) = parse(b)?;
    Some(to_days(by, bm, bd) - to_days(ay, am, ad))
}

/// 按月推进：保留锚定日 `anchor_day`，目标月没有该日则夹到月末（1/31 + 1 月 → 2/28，再 +1 月回到 3/31）。
pub fn add_months(date: &str, months: i64, anchor_day: Option<u32>) -> Option<String> {
    let (y, m, d) = parse(date)?;
    let anchor = anchor_day.unwrap_or(d).clamp(1, 31);
    let total = y as i64 * 12 + (m as i64 - 1) + months;
    let ny = total.div_euclid(12) as i32;
    let nm = (total.rem_euclid(12) + 1) as u32;
    let nd = anchor.min(days_in_month(ny, nm));
    Some(fmt(ny, nm, nd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_validation() {
        assert!(parse("2026-12-29").is_some());
        assert!(parse("2026-02-29").is_none());
        assert!(parse("2024-02-29").is_some());
        assert!(parse("2026-13-01").is_none());
        assert!(parse("2026-1-1").is_none());
        assert!(parse("2026/12/01").is_none());
    }

    #[test]
    fn day_diff_basics() {
        assert_eq!(diff("2026-12-29", "2026-12-29"), Some(0));
        assert_eq!(diff("2026-12-29", "2026-12-30"), Some(1));
        assert_eq!(diff("2026-12-29", "2027-01-01"), Some(3));
        assert_eq!(diff("2026-12-29", "2026-12-28"), Some(-1));
        assert_eq!(diff("2024-02-28", "2024-03-01"), Some(2));
        assert_eq!(diff("2026-02-28", "2026-03-01"), Some(1));
        assert_eq!(diff("2025-12-31", "2026-01-01"), Some(1));
    }

    #[test]
    fn roundtrip_days() {
        for &(y, m, d) in &[(1970, 1, 1), (2000, 2, 29), (2026, 12, 29), (2100, 3, 1), (1969, 12, 31)] {
            let z = to_days(y, m, d);
            assert_eq!(from_days(z), (y, m, d));
        }
    }

    #[test]
    fn add_months_anchor_clamp() {
        // 1/31 锚定 31：2 月夹到 28，再回 3/31 不漂移
        let feb = add_months("2026-01-31", 1, Some(31)).unwrap();
        assert_eq!(feb, "2026-02-28");
        let mar = add_months(&feb, 1, Some(31)).unwrap();
        assert_eq!(mar, "2026-03-31");
        // 闰年
        assert_eq!(add_months("2024-01-31", 1, Some(31)).unwrap(), "2024-02-29");
        // 跨年
        assert_eq!(add_months("2026-11-15", 3, Some(15)).unwrap(), "2027-02-15");
        // 缺省锚定日取当前日
        assert_eq!(add_months("2026-03-31", 1, None).unwrap(), "2026-04-30");
    }
}
