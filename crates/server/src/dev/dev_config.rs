use std::sync::atomic::{AtomicU64, Ordering};

/// Server-side development configuration.
/// When dev_mode is false, all gameplay behaves normally.
#[derive(Debug)]
pub struct DevConfig {
    /// Whether dev mode is active
    pub dev_mode: bool,
    /// Duration divisor: all action durations are divided by this factor.
    /// 1 = normal, 10 = 10x faster, 1000 = near-instant
    /// Can change while the server runs.
    speed_factor: AtomicU64,
    /// Skip resource validation (allow crafting/building without ingredients)
    pub bypass_resources: bool,
    /// Hours to add to the clock of the computer.
    hour_shift: u32,
    /// Each night has the moon of the wolves.
    pub wolf_moon: bool,
    /// The species that people outside meet soon after their player arrives.
    pub encounter: Option<String>,
    /// How many raiders come to the lord of a player soon after their player arrives.
    pub raid: Option<u32>,
    /// A domain may send a team out whatever it has.
    pub survey: bool,
}

impl DevConfig {
    /// Load from environment variables.
    /// DEV_MODE=true enables dev mode
    /// DEV_SPEED_FACTOR=10 (default: 10 when dev mode, 1 otherwise)
    /// DEV_BYPASS_RESOURCES=true (default: same as DEV_MODE)
    /// DEV_DAY_OF_YEAR=170 starts the server on that day (0 to 365), whatever the clock says: the
    /// fields, the cold and what keeps follow it
    /// DEV_HOUR=22 starts the server at that hour (0 to 23): the wild animals follow it
    /// DEV_WOLF_MOON=true gives each night the moon of the wolves
    /// DEV_ENCOUNTER=wolf (or bear) makes people outside meet some, 30 seconds after their player
    /// arrives
    /// DEV_RAID=40 brings so many raiders near the lord of a player who has groups there, 30 seconds
    /// after the player arrives
    /// DEV_SURVEY=true lets a domain send a team to mark out a parcel, whatever its people and its
    /// dwellings
    pub fn from_env() -> Self {
        let dev_mode = std::env::var("DEV_MODE")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false);

        let speed_factor = if dev_mode {
            std::env::var("DEV_SPEED_FACTOR")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(10)
        } else {
            1
        };

        let bypass_resources = if dev_mode {
            std::env::var("DEV_BYPASS_RESOURCES")
                .map(|v| v == "true" || v == "1")
                .unwrap_or(true) // default: bypass when dev mode
        } else {
            false
        };

        let day = std::env::var("DEV_DAY_OF_YEAR").ok().and_then(|v| v.parse::<f64>().ok());
        if let Some(day) = day.filter(|day| dev_mode && day.is_finite()) {
            shared::goods::shift_season(day - shared::goods::day_of_year());
        }

        let hour = std::env::var("DEV_HOUR").ok().and_then(|v| v.parse::<u32>().ok());
        let hour_shift = hour.filter(|hour| dev_mode && *hour < 24).map_or(0, |hour| hour + 24 - clock_hour());

        Self {
            dev_mode,
            speed_factor: AtomicU64::new(speed_factor),
            bypass_resources,
            hour_shift,
            encounter: std::env::var("DEV_ENCOUNTER").ok().filter(|_| dev_mode),
            raid: std::env::var("DEV_RAID").ok().filter(|_| dev_mode).and_then(|count| count.parse().ok()),
            survey: dev_mode && std::env::var("DEV_SURVEY").is_ok_and(|v| v == "true" || v == "1"),
            wolf_moon: dev_mode && std::env::var("DEV_WOLF_MOON").is_ok_and(|v| v == "true" || v == "1"),
        }
    }

    /// From 0 to 23, by the clock of the computer.
    pub fn hour(&self) -> u32 {
        (clock_hour() + self.hour_shift) % 24
    }

    pub fn speed_factor(&self) -> u64 {
        self.speed_factor.load(Ordering::Relaxed)
    }

    /// For the actions to come.
    pub fn set_speed_factor(&self, factor: u64) {
        self.speed_factor.store(factor.max(1), Ordering::Relaxed);
    }

    /// Apply speed factor to a duration in milliseconds.
    pub fn apply_speed(&self, duration_ms: u64) -> u64 {
        let factor = self.speed_factor();
        if factor <= 1 {
            duration_ms
        } else {
            (duration_ms / factor).max(500) // minimum 500ms
        }
    }

    /// Whether resource checks should be skipped.
    pub fn skip_resource_check(&self) -> bool {
        self.bypass_resources
    }
}

fn clock_hour() -> u32 {
    chrono::Timelike::hour(&chrono::Local::now())
}
