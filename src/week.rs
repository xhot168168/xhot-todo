//! 周条用到的日期计算。一周从周一开始。

use jiff::{ToSpan, Zoned, civil::Date};

pub fn today() -> Date {
    Zoned::now().date()
}

/// `date` 所在那一周的周一到周日。
pub fn days(date: Date) -> [Date; 7] {
    let monday = date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days());
    std::array::from_fn(|i| monday.saturating_add((i as i64).days()))
}

/// 往后（或往前）挪几周，星期几不变。
pub fn shift(date: Date, weeks: i64) -> Date {
    date.saturating_add(weeks.weeks())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn week_starts_on_monday() {
        // 2026-12-27 是周日，应算在 21 日开始的那一周。
        for day in [date(2026, 12, 21), date(2026, 12, 24), date(2026, 12, 27)] {
            let week = days(day);
            assert_eq!(week[0], date(2026, 12, 21));
            assert_eq!(week[6], date(2026, 12, 27));
        }
    }

    #[test]
    fn week_can_span_two_years() {
        let week = days(date(2027, 1, 1));
        assert_eq!(week[0], date(2026, 12, 28));
        assert_eq!(week[6], date(2027, 1, 3));
    }

    #[test]
    fn shift_keeps_the_weekday() {
        assert_eq!(shift(date(2026, 12, 27), 1), date(2027, 1, 3));
        assert_eq!(shift(date(2026, 12, 27), -1), date(2026, 12, 20));
    }
}
