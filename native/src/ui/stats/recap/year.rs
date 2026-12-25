//! The Recap's calendar and its small sums, apart from the drawing. Rust counts
//! (`topify_core::stats`); this owns the year, in the system's local time.

use chrono::{Datelike as _, Days, Local, NaiveDate, NaiveTime, TimeZone as _};

/// Days with a play the song of the year needs before its slide shows its grid: fewer, and the
/// grid shows a week's obsession, not a habit.
pub const SONG_DAYS_MIN: usize = 20;

/// The year a Recap looks back on: this one in December, the one just ended in January. None the
/// rest of the year, when nothing offers it.
pub fn season(today: NaiveDate) -> Option<i32> {
    match today.month() {
        12 => Some(today.year()),
        1 => Some(today.year() - 1),
        _ => None,
    }
}

/// `[since, until)` in unix seconds: local midnight on 1 January to the next one.
pub fn window(year: i32) -> (i64, i64) {
    let at = |y| {
        let day = NaiveDate::from_ymd_opt(y, 1, 1).unwrap_or_default().and_time(NaiveTime::MIN);
        Local.from_local_datetime(&day).earliest().map_or(0, |d| d.timestamp())
    };
    (at(year), at(year + 1))
}

pub fn date_of(key: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(key, "%Y-%m-%d").ok()
}

/// The longest run of days in a row in `days` (oldest first, only days with a play).
pub fn longest_run(days: &[(String, i64)]) -> usize {
    let dates = days.iter().filter_map(|(k, _)| date_of(k));
    let (best, _, _) = dates.fold((0, 0, None::<NaiveDate>), |(best, run, last), d| {
        let run = if last.and_then(|l| l.succ_opt()) == Some(d) { run + 1 } else { 1 };
        (best.max(run), run, Some(d))
    });
    best
}

/// The day with the most listening, the earlier one on a tie.
pub fn biggest_day(days: &[(String, i64)]) -> Option<(NaiveDate, i64)> {
    let top = days.iter().rev().max_by_key(|(_, secs)| *secs).filter(|(_, secs)| *secs > 0)?;
    Some((date_of(&top.0)?, top.1))
}

/// Seconds per hour of the day, the weekdays folded together.
pub fn by_hour(hours: &[i64]) -> [i64; 24] {
    let mut out = [0; 24];
    for (i, secs) in hours.iter().enumerate() {
        out[i % 24] += secs;
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Loyalist,
    Replayer,
    Explorer,
    Curator,
}

pub const KINDS: [Kind; 4] = [Kind::Loyalist, Kind::Replayer, Kind::Explorer, Kind::Curator];

/// Which kind of listener the year shows. First match wins: one artist with a quarter of the time,
/// one song with a twentieth of the plays (or few songs played many times each), mostly different
/// songs, else a bit of everything.
pub fn kind(secs: i64, plays: i64, songs: i64, artist_secs: i64, song_plays: i64) -> Kind {
    let share = |a: i64, b: i64| if b > 0 { a as f64 / b as f64 } else { 0. };
    if share(artist_secs, secs) >= 0.25 {
        Kind::Loyalist
    } else if share(song_plays, plays) >= 0.05 || share(plays, songs.max(1)) >= 4. {
        Kind::Replayer
    } else if share(songs, plays) >= 0.6 {
        Kind::Explorer
    } else {
        Kind::Curator
    }
}

/// A song's length ("3:45", "1:02:10") in seconds, 0 when unknown.
pub fn length_of(duration: Option<&str>) -> i64 {
    let parts: Option<Vec<i64>> =
        duration.unwrap_or_default().trim().split(':').map(|p| p.parse().ok()).collect();
    match parts.as_deref() {
        Some([m, s]) => m * 60 + s,
        Some([h, m, s]) => (h * 60 + m) * 60 + s,
        _ => 0,
    }
}

/// Where a slide's song starts: a third of the way in, where a chorus usually is, with at least
/// 45 s left to hear. From the top when the length is unknown.
pub fn preview_at(duration: Option<&str>) -> f64 {
    let len = length_of(duration);
    ((len as f64 / 3.).round() as i64).min(len - 45).max(0) as f64
}

/// The song of the year's grid: a column per week, Sunday first, from `from` to `to`. A cell is that
/// day's plays, None outside the range; the date is the month that starts in the column.
pub struct Week {
    pub days: [Option<i64>; 7],
    pub month: Option<NaiveDate>,
}

pub fn weeks(days: &[(String, i64)], from: NaiveDate, to: NaiveDate) -> Vec<Week> {
    let plays: std::collections::HashMap<NaiveDate, i64> =
        days.iter().filter_map(|(k, n)| Some((date_of(k)?, *n))).collect();
    let back = u64::from(from.weekday().num_days_from_sunday());
    let start = from.checked_sub_days(Days::new(back)).unwrap_or(from);
    let count = (to - start).num_days().max(0) as usize / 7 + 1;
    let day = |week: usize, d: usize| start + Days::new((week * 7 + d) as u64);
    let mut out: Vec<Week> = (0..count)
        .map(|w| {
            let inside = |d: &NaiveDate| *d >= from && *d <= to;
            let cell = |d: usize| {
                Some(day(w, d)).filter(inside).map(|d| plays.get(&d).copied().unwrap_or(0))
            };
            Week {
                days: std::array::from_fn(cell),
                month: (0..7).map(|d| day(w, d)).find(|d| inside(d) && d.day() == 1),
            }
        })
        .collect();
    // The first column names its month too, unless the next name would sit on top of it.
    if out.iter().take(3).all(|w| w.month.is_none()) {
        if let Some(first) = out.first_mut() {
            first.month = Some(from);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }
    fn days(v: &[(&str, i64)]) -> Vec<(String, i64)> {
        v.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()
    }

    #[test]
    fn it_is_offered_in_december_and_january() {
        assert_eq!(season(day(2026, 12, 1)), Some(2026));
        assert_eq!(season(day(2027, 1, 31)), Some(2026));
        assert_eq!(season(day(2027, 2, 1)), None);
        let (since, until) = window(2026);
        assert_eq!((until - since) / 86_400, 365);
    }

    #[test]
    fn runs_and_the_biggest_day() {
        let d = days(&[("2026-02-27", 5), ("2026-02-28", 9), ("2026-03-01", 9), ("2026-03-03", 1)]);
        assert_eq!(longest_run(&d), 3);
        assert_eq!(biggest_day(&d), Some((day(2026, 2, 28), 9)));
        assert_eq!((longest_run(&[]), biggest_day(&[])), (0, None));
    }

    #[test]
    fn the_kinds_of_listener() {
        assert_eq!(kind(100, 100, 50, 25, 1), Kind::Loyalist);
        assert_eq!(kind(100, 100, 50, 10, 5), Kind::Replayer);
        assert_eq!(kind(100, 100, 60, 10, 1), Kind::Explorer);
        assert_eq!(kind(100, 100, 40, 10, 1), Kind::Curator);
        assert_eq!(kind(0, 0, 0, 0, 0), Kind::Curator);
    }

    #[test]
    fn a_preview_starts_near_the_chorus() {
        assert_eq!(length_of(Some("1:02:10")), 3730);
        assert_eq!(preview_at(Some("3:00")), 60.);
        assert_eq!(preview_at(Some("0:50")), 5.);
        assert_eq!((preview_at(Some("live")), preview_at(None)), (0., 0.));
    }

    #[test]
    fn the_grid_covers_whole_weeks() {
        // 1 January 2026 was a Thursday.
        let w = weeks(&days(&[("2026-01-02", 3)]), day(2026, 1, 1), day(2026, 1, 12));
        assert_eq!(w.len(), 3);
        assert_eq!(w[0].days, [None, None, None, None, Some(0), Some(3), Some(0)]);
        assert_eq!(w[0].month, Some(day(2026, 1, 1)));
        assert_eq!(w[2].days[2], None);
    }
}
