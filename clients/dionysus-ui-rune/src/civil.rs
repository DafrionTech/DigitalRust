//! Civil (proleptic Gregorian) dates for the date field and its calendar: parsing `YYYY-MM-DD`,
//! month lengths, weekdays and day arithmetic. No time zone and no time of day.

/// A calendar date. Only [`Date::parse`] and the arithmetic below make one, so it is always real.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// Monday first, as ISO 8601 numbers the week.
pub const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    /// `YYYY-MM-DD` with a real month and day, else none.
    pub fn parse(text: &str) -> Option<Date> {
        let b = text.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let number = |r: std::ops::Range<usize>| b[r.clone()].iter().all(u8::is_ascii_digit).then(|| text[r].parse().ok()).flatten();
        let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
        let date = Date { year: i32::try_from(year).ok()?, month, day };
        ((1..=12).contains(&month) && (1..=days_in_month(date.year, month)).contains(&day)).then_some(date)
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    pub fn days(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The date `days` after 1970-01-01 (`civil_from_days`).
    pub fn from_days(days: i64) -> Date {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Date { year: (yoe + era * 400 + i64::from(month <= 2)) as i32, month, day }
    }

    /// 0 for Monday to 6 for Sunday (1970-01-01 was a Thursday).
    pub fn weekday(self) -> usize {
        (self.days() + 3).rem_euclid(7) as usize
    }

    pub fn add_days(self, n: i64) -> Date {
        Date::from_days(self.days() + n)
    }

    /// The same day `n` months later, or that month's last day when it is shorter (Jan 31 + 1 →
    /// Feb 28 or 29).
    pub fn add_months(self, n: i32) -> Date {
        let index = self.year * 12 + self.month as i32 - 1 + n;
        let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
        Date { year, month, day: self.day.min(days_in_month(year, month)) }
    }

    /// "Saturday 12 March 1927", as a screen reader says a day of the calendar.
    pub fn spoken(self) -> String {
        format!("{} {} {} {}", WEEKDAYS[self.weekday()], self.day, MONTHS[self.month as usize - 1], self.year)
    }

    /// The month's days as the calendar lays them out: six weeks of seven, Monday first, `None`
    /// before the first and after the last.
    pub fn month_grid(self) -> [Option<Date>; 42] {
        let first = Date { day: 1, ..self };
        let lead = first.weekday();
        let n = days_in_month(self.year, self.month) as usize;
        std::array::from_fn(|i| (lead..lead + n).contains(&i).then(|| Date { day: (i - lead + 1) as u32, ..first }))
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Today in UTC by `now`.
pub fn today(now: std::time::SystemTime) -> Date {
    let secs = match now.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    Date::from_days(secs.div_euclid(86_400))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn parses_only_real_iso_dates() {
        for good in ["2026-12-01", "2024-02-29", "1927-03-31", "2000-02-29", "0001-01-01"] {
            assert_eq!(d(good).to_string(), good);
        }
        for bad in ["", "2026-13-01", "2026-02-29", "1900-02-29", "2026-1-01", "2026/12/01", "20261201", "2026-12-001", "2026-04-31", "2026-00-10", "2026-01-00", "+026-01-01", "2026-12-0a"] {
            assert_eq!(Date::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn leap_years_and_month_lengths() {
        assert!(is_leap(2024) && is_leap(2000) && !is_leap(1900) && !is_leap(2026));
        let lengths: Vec<u32> = (1..=12).map(|m| days_in_month(2026, m)).collect();
        assert_eq!(lengths, [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]);
        assert_eq!(days_in_month(2024, 2), 29);
    }

    #[test]
    fn days_round_trip_and_weekdays() {
        assert_eq!(d("1970-01-01").days(), 0);
        assert_eq!(Date::from_days(-1), d("1969-12-31"));
        for text in ["1927-03-12", "2000-02-29", "2026-12-01", "1600-03-01", "2400-12-31"] {
            assert_eq!(Date::from_days(d(text).days()), d(text));
        }
        // Known weekdays (0 = Monday): 1927-03-01 Tuesday, 2000-01-01 Saturday, 2026-12-01 Tuesday.
        assert_eq!([d("1927-03-01").weekday(), d("2000-01-01").weekday(), d("2026-12-01").weekday(), d("1970-01-01").weekday()], [1, 5, 1, 3]);
        assert_eq!(d("1927-03-12").spoken(), "Saturday 12 March 1927");
    }

    #[test]
    fn arithmetic_crosses_months_and_years() {
        assert_eq!(d("2026-12-31").add_days(1), d("2027-01-01"));
        assert_eq!(d("2024-03-01").add_days(-1), d("2024-02-29"));
        assert_eq!(d("2026-01-31").add_months(1), d("2026-02-28"));
        assert_eq!(d("2024-01-31").add_months(1), d("2024-02-29"));
        assert_eq!(d("2026-01-15").add_months(-1), d("2025-12-15"));
        assert_eq!(d("2026-12-15").add_months(1), d("2027-01-15"));
    }

    #[test]
    fn the_month_grid_starts_on_the_first_days_weekday() {
        // March 1927 starts on a Tuesday: one empty cell, then 31 days.
        let grid = d("1927-03-12").month_grid();
        assert_eq!(grid[0], None);
        assert_eq!(grid[1], Some(d("1927-03-01")));
        assert_eq!(grid[31], Some(d("1927-03-31")));
        assert!(grid[32..].iter().all(Option::is_none));
        // February 2026 starts on a Sunday: six empty cells.
        let feb = d("2026-02-10").month_grid();
        assert_eq!(feb.iter().position(Option::is_some), Some(6));
        assert_eq!(feb.iter().flatten().count(), 28);
    }

    #[test]
    fn today_is_the_utc_day() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_795_867_200);
        assert_eq!(today(at), d("2026-11-28"));
    }
}
