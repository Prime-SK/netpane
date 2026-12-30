use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use netpane_core_model::TimeRange;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsagePeriodMode {
    #[default]
    Day,
    Week,
    Month,
    Custom,
}

impl UsagePeriodMode {
    pub const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Custom];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Day => "Day",
            Self::Week => "Week",
            Self::Month => "Month",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageDateSelection {
    pub mode: UsagePeriodMode,
    /// Anchor date: exact day for `Day`, any date inside Sun..=Sat for `Week`, 1st of month for `Month`.
    pub anchor: NaiveDate,
    pub custom_start: NaiveDate,
    pub custom_end: NaiveDate,
}

pub const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

pub const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn today_local() -> NaiveDate {
    Local::now().date_naive()
}

pub fn start_of_week(d: NaiveDate) -> NaiveDate {
    let offset = i64::from(d.weekday().num_days_from_sunday());
    d - Duration::days(offset)
}

pub fn end_of_week(d: NaiveDate) -> NaiveDate {
    start_of_week(d) + Duration::days(6)
}

pub fn first_of_month(year: i32, month: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_else(today_local)
}

pub fn last_of_month(year: i32, month: u32) -> NaiveDate {
    let (ny, nm) = if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    first_of_month(ny, nm) - Duration::days(1)
}

pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let ny = total.div_euclid(12);
    let nm = (total.rem_euclid(12) + 1) as u32;
    (ny, nm)
}

pub fn default_usage_selection() -> UsageDateSelection {
    let today = today_local();
    UsageDateSelection {
        mode: UsagePeriodMode::Day,
        anchor: today,
        custom_start: today - Duration::days(6),
        custom_end: today,
    }
}

fn local_day_start_ts(d: NaiveDate) -> i64 {
    let Some(naive) = d.and_hms_opt(0, 0, 0) else {
        return 0;
    };
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|dt| dt.timestamp())
        .unwrap_or_else(|| naive.and_utc().timestamp())
}

fn local_day_end_ts(d: NaiveDate) -> i64 {
    let Some(naive) = d.and_hms_opt(23, 59, 59) else {
        return 0;
    };
    Local
        .from_local_datetime(&naive)
        .latest()
        .map(|dt| dt.timestamp())
        .unwrap_or_else(|| naive.and_utc().timestamp())
}

/// Converts a [`UsageDateSelection`] into exact local-time UNIX epoch bounds `[start_ts, end_ts]`.
pub fn resolve_usage_time_range(sel: &UsageDateSelection) -> TimeRange {
    let (lo, hi) = match sel.mode {
        UsagePeriodMode::Day => (sel.anchor, sel.anchor),
        UsagePeriodMode::Week => (start_of_week(sel.anchor), end_of_week(sel.anchor)),
        UsagePeriodMode::Month => (
            first_of_month(sel.anchor.year(), sel.anchor.month()),
            last_of_month(sel.anchor.year(), sel.anchor.month()),
        ),
        UsagePeriodMode::Custom => {
            if sel.custom_start <= sel.custom_end {
                (sel.custom_start, sel.custom_end)
            } else {
                (sel.custom_end, sel.custom_start)
            }
        }
    };
    TimeRange {
        start_ts: local_day_start_ts(lo),
        end_ts: local_day_end_ts(hi),
    }
}

pub fn format_selection_label(sel: &UsageDateSelection, today: NaiveDate) -> String {
    match sel.mode {
        UsagePeriodMode::Day => {
            let m = MONTH_NAMES[(sel.anchor.month() as usize - 1).min(11)];
            if sel.anchor.year() == today.year() {
                format!("{m} {}", sel.anchor.day())
            } else {
                format!("{m} {}, {}", sel.anchor.day(), sel.anchor.year())
            }
        }
        UsagePeriodMode::Week => {
            let s = start_of_week(sel.anchor);
            let e = end_of_week(sel.anchor);
            let sm = MONTH_SHORT[(s.month() as usize - 1).min(11)];
            let em = MONTH_SHORT[(e.month() as usize - 1).min(11)];
            format!(
                "{sm} {}, {} - {em} {}, {}",
                s.day(),
                s.year(),
                e.day(),
                e.year()
            )
        }
        UsagePeriodMode::Month => {
            let m = MONTH_NAMES[(sel.anchor.month() as usize - 1).min(11)];
            format!("{m} {}", sel.anchor.year())
        }
        UsagePeriodMode::Custom => {
            let (lo, hi) = if sel.custom_start <= sel.custom_end {
                (sel.custom_start, sel.custom_end)
            } else {
                (sel.custom_end, sel.custom_start)
            };
            let sm = MONTH_SHORT[(lo.month() as usize - 1).min(11)];
            let em = MONTH_SHORT[(hi.month() as usize - 1).min(11)];
            if lo.year() != today.year() || hi.year() != today.year() {
                format!(
                    "{sm} {}, {} - {em} {}, {}",
                    lo.day(),
                    lo.year(),
                    hi.day(),
                    hi.year()
                )
            } else {
                format!("{sm} {} - {em} {}", lo.day(), hi.day())
            }
        }
    }
}

/// Builds the 42-day (6 rows x 7 cols, Sun..Sat) calendar matrix for `(year, month)`.
pub fn build_calendar_cells(year: i32, month: u32) -> Vec<NaiveDate> {
    let first = first_of_month(year, month);
    let offset = i64::from(first.weekday().num_days_from_sunday());
    let grid_start = first - Duration::days(offset);
    (0..42).map(|i| grid_start + Duration::days(i)).collect()
}

pub fn can_step_forward(sel: &UsageDateSelection, today: NaiveDate) -> bool {
    match sel.mode {
        UsagePeriodMode::Day => sel.anchor < today,
        UsagePeriodMode::Week => start_of_week(sel.anchor) < start_of_week(today),
        UsagePeriodMode::Month => {
            sel.anchor.year() < today.year()
                || (sel.anchor.year() == today.year() && sel.anchor.month() < today.month())
        }
        UsagePeriodMode::Custom => false,
    }
}

pub fn step_selection(
    sel: &UsageDateSelection,
    delta: i32,
    today: NaiveDate,
) -> UsageDateSelection {
    if delta > 0 && !can_step_forward(sel, today) {
        return sel.clone();
    }
    let mut next = sel.clone();
    match sel.mode {
        UsagePeriodMode::Day => {
            let cand = sel.anchor + Duration::days(i64::from(delta));
            if cand <= today {
                next.anchor = cand;
            }
        }
        UsagePeriodMode::Week => {
            let cand = start_of_week(sel.anchor) + Duration::days(i64::from(delta) * 7);
            if cand <= start_of_week(today) {
                next.anchor = cand;
            }
        }
        UsagePeriodMode::Month => {
            let (ny, nm) = shift_month(sel.anchor.year(), sel.anchor.month(), delta);
            let cand = first_of_month(ny, nm);
            if ny < today.year() || (ny == today.year() && nm <= today.month()) {
                next.anchor = cand;
            }
        }
        UsagePeriodMode::Custom => {}
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_leap_february_month_bounds() {
        let Some(feb) = NaiveDate::from_ymd_opt(2024, 2, 10) else {
            return;
        };
        let sel = UsageDateSelection {
            mode: UsagePeriodMode::Month,
            anchor: feb,
            custom_start: feb,
            custom_end: feb,
        };
        let range = resolve_usage_time_range(&sel);
        // 29 days in Feb 2024 -> 29 * 86400 - 1 seconds (within DST tolerance)
        let span = range.end_ts - range.start_ts;
        assert!((29 * 86_400 - 3700..=29 * 86_400 + 3700).contains(&span));
    }

    #[test]
    fn custom_range_handles_reversed_order() {
        let Some(a) = NaiveDate::from_ymd_opt(2026, 12, 20) else {
            return;
        };
        let Some(b) = NaiveDate::from_ymd_opt(2026, 12, 10) else {
            return;
        };
        let sel = UsageDateSelection {
            mode: UsagePeriodMode::Custom,
            anchor: a,
            custom_start: a,
            custom_end: b,
        };
        let range = resolve_usage_time_range(&sel);
        assert!(range.end_ts > range.start_ts);
        let label = format_selection_label(&sel, a);
        assert_eq!(label, "Dec 10 - Dec 20");
    }

    #[test]
    fn calendar_grid_starts_on_sunday_with_42_cells() {
        let cells = build_calendar_cells(2026, 12);
        assert_eq!(cells.len(), 42);
        assert_eq!(cells[0].weekday(), chrono::Weekday::Sun);
    }
}
