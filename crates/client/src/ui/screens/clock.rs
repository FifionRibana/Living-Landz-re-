//! The date and hour of the game: those of the computer, until the server sends its own.

use chrono::{Datelike, Local, Timelike};

use crate::state::resources::GameTimeConfig;
use crate::ui::text::Key;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Season {
    Winter,
    Spring,
    Summer,
    Autumn,
}

impl Season {
    pub const ALL: [Self; 4] = [Self::Winter, Self::Spring, Self::Summer, Self::Autumn];

    pub fn today() -> Self {
        let today = Local::now();
        Self::of(today.month(), today.day())
    }

    fn of(month: u32, day: u32) -> Self {
        match month * 100 + day {
            320..=620 => Self::Spring,
            621..=921 => Self::Summer,
            922..=1220 => Self::Autumn,
            _ => Self::Winter,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Winter => "gel",
            Self::Spring => "fleur",
            Self::Summer => "epi",
            Self::Autumn => "feuille",
        }
    }

    pub fn name(self) -> Key {
        match self {
            Self::Winter => Key::Winter,
            Self::Spring => Key::Spring,
            Self::Summer => Key::Summer,
            Self::Autumn => Key::Autumn,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Now {
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub season: Season,
    /// From 0, new, to 7.
    pub moon: u32,
}

impl Now {
    pub fn get(config: &GameTimeConfig) -> Self {
        let now = Local::now();
        let (month, day) = (now.month(), now.day());
        let new_moon = chrono::NaiveDate::from_ymd_opt(2000, 1, 6).expect("a real date");
        let age = (now.date_naive() - new_moon).num_days() as f32 / 29.53;
        Self {
            month,
            day,
            hour: (now.hour() as i32 + config.hours_offset).rem_euclid(24) as u32,
            season: Season::of(month, day),
            moon: (age.fract() * 8.0) as u32 % 8,
        }
    }

    /// Daylight, for the icon of the hour.
    pub fn is_day(&self) -> bool {
        (7..20).contains(&self.hour)
    }
}

/// The season to come, and in how many days.
pub fn next_season() -> (Season, u32) {
    let today = Local::now().date_naive();
    let season = |days: u32| {
        let day = today + chrono::Days::new(days as u64);
        Season::of(day.month(), day.day())
    };
    let days = (1..).find(|days| season(*days) != season(0)).unwrap_or(0);
    (season(days), days)
}

/// When something ends, in the fewest words. `now` and `end` are in seconds.
pub fn until(now: u64, end: u64) -> String {
    let left = end.saturating_sub(now);
    let day = |time: u64| {
        chrono::DateTime::from_timestamp(time as i64, 0).map(|t| t.with_timezone(&Local))
    };
    match left {
        // By steps, so that the screen does not change every second.
        0..60 => Key::InSeconds.with(left.div_ceil(5) * 5),
        60..3600 => Key::InMinutes.with(left.div_ceil(60)),
        _ => {
            let (Some(now), Some(end)) = (day(now), day(end)) else {
                return Key::Unknown.into();
            };
            match (end.date_naive() - now.date_naive()).num_days() {
                0 => Key::AtHour.with(end.hour()),
                1 => Key::Tomorrow.into(),
                days => Key::InDays.with(days),
            }
        }
    }
}

/// The day of a past or future moment: "21 mars", or "mai 2028" when it is not of this year.
pub fn date(seconds: u64) -> String {
    let Some(day) = chrono::DateTime::from_timestamp(seconds as i64, 0) else {
        return Key::Unknown.into();
    };
    let (day, today) = (day.with_timezone(&Local), Local::now());
    let month = crate::ui::text::month(day.month());
    if day.date_naive() == today.date_naive() {
        Key::Today.into()
    } else if (day - today).num_days().abs() < 180 {
        format!("{} {month}", day.day())
    } else {
        format!("{month} {}", day.year())
    }
}

/// How long something takes.
pub fn duration(seconds: i32) -> String {
    match seconds {
        ..60 => Key::InSeconds.with(seconds),
        60..3600 => Key::InMinutes.with((seconds + 59) / 60),
        3600..86400 => Key::AtHour.with((seconds + 3599) / 3600),
        _ => Key::InDays.with((seconds + 86399) / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_waits_are_counted_down() {
        assert_eq!(until(100, 90), "0 s");
        assert_eq!(until(100, 112), "15 s");
        assert_eq!(until(100, 100 + 61), "2 min");
        assert_eq!(until(0, 10 * 86400), "10 j");
        assert_eq!(duration(5400), "2 h");
    }
}
