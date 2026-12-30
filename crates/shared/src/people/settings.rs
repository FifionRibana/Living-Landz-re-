//! Every setting of the people. No other number may lie about elsewhere.

/// Hours of practice that make a level 20.
pub const HOURS_AT_TOP: f64 = 15_000.0;
pub const TOP_LEVEL: f64 = 20.0;
/// The level is the `LEVEL_POWER`th root of the hours.
pub const LEVEL_POWER: i32 = 4;

/// Share of the hours that goes to the neighbouring skills.
pub const STRONG_LINK: f64 = 0.20;
pub const MEDIUM_LINK: f64 = 0.03;
pub const WEAK_LINK: f64 = 0.005;
/// Share that goes to the basic gesture.
pub const BASIC_SHARE: f64 = 0.30;
/// Learning speed of the second skill of a trade, then of a skill outside the trade.
pub const SECOND_SKILL: f64 = 0.8;
pub const OUTSIDE_TRADE: f64 = 0.5;

/// Days without practice before anything is forgotten.
pub const FORGET_AFTER_DAYS: f64 = 14.0;
pub const FORGET_HOURS_PER_DAY: f64 = 12.0;
/// Nobody falls under this share of their best level.
pub const FORGET_FLOOR: f64 = 0.5;

/// Real days in a year of life.
pub const DAYS_PER_YEAR: f64 = 16.0;
pub const ADULT_AGE: f64 = 18.0;
pub const YEARS_PER_GLOBAL_LEVEL: f64 = 2.0;
/// From this age, one point is lost every so many years.
pub const VIGOR_DECLINE: (f64, f64) = (40.0, 4.0);
pub const DEXTERITY_DECLINE: (f64, f64) = (40.0, 6.0);
/// The age that gives one point of mind.
pub const WISE_AGE: f64 = 50.0;

/// Level of the basic gestures of any adult, then of a settler.
pub const BASIC_LEVEL: f64 = 2.0;
pub const SETTLER_BASIC_LEVEL: f64 = 4.0;
/// The player's character has this in every statistic.
pub const LORD_STAT: i32 = 11;

/// A master must be this many levels ahead, and brings at most this much.
pub const MASTER_LEAD: f64 = 3.0;
pub const MASTER_BONUS: f64 = 0.5;
/// Above this level a master brings nothing.
pub const MASTER_USELESS_LEVEL: f64 = 16.0;
/// Speed at work of someone who teaches meanwhile. Not in the reference: to be confirmed.
pub const TEACHING_SPEED: f64 = 0.8;

/// Nobody works slower than this.
pub const SLOWEST: f64 = 0.25;
/// Quality of an ordinary tool or material, from 0 to 100.
pub const ORDINARY_QUALITY: f64 = 50.0;

/// Hours of a training session, before the factor of the development mode.
pub const TRAINING_HOURS: f64 = 1.0;
/// Crafting and harvesting last this many times what the data say: orders repeat by themselves.
pub const WORK_DURATION_FACTOR: i64 = 20;
