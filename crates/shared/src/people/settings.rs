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

/// Natural death: from this age, this chance a year, times this for each year more.
pub const DEATH_FROM: f64 = 58.0;
pub const DEATH_BASE: f64 = 0.03;
pub const DEATH_RISE: f64 = 1.12;
/// A child falls between the parents, or this many points beyond.
pub const INHERITED_SPREAD: f64 = 2.0;
/// Share of the traits of birth that come from a parent.
pub const INHERITED_TRAITS: f64 = 0.5;

/// Years of practice looked at for the promise of a level.
pub const WORKING_YEARS: f64 = 40.0;

/// Level of the basic gestures of any adult, then of a settler.
pub const BASIC_LEVEL: f64 = 2.0;
pub const SETTLER_BASIC_LEVEL: f64 = 4.0;
/// A settler has at least this in vigor and will.
pub const SETTLER_LEAST: i32 = 8;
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
/// Causes given with a number.
pub const CAUSES_TOLD: usize = 3;
/// Speed with bare hands, when the work asks for a tool.
pub const NO_TOOL: f64 = 0.8;
/// Quality of an ordinary tool, material or workshop, from 0 to 100.
pub const ORDINARY_QUALITY: f64 = 50.0;

/// Hours of a training session, before the factor of the development mode. Sessions follow one
/// another until a new order.
pub const TRAINING_HOURS: f64 = 0.25;

/// Tiredness and stress go from 0 to 100, and so does happiness. These are points an hour.
pub const TIRING: f64 = 5.0;
pub const RECOVERY: f64 = 8.0;
pub const STRESSING: f64 = 0.35;
pub const CALMING: f64 = 0.60;
/// How much faster stress falls near a tavern, a temple or baths.
pub const SOOTHING: f64 = 1.5;
/// People stop by themselves from this fatigue or this stress, and start again under the others.
pub const REST_FROM: (f64, f64) = (70.0, 60.0);
pub const REST_UNTIL: (f64, f64) = (10.0, 40.0);
/// From this fatigue work slows down, down to this speed.
pub const EXHAUSTED: (f64, f64) = (80.0, 0.7);
/// In crisis from this stress. A day of it is this chance of breaking down, more or less with will.
pub const CRISIS: f64 = 80.0;
pub const BREAKING: f64 = 0.10;
/// Stress falls to this afterwards.
pub const AFTER_CRISIS: f64 = 50.0;
/// Share of the crises that give a virtue: always, and for each point of will.
pub const VIRTUE: (f64, f64) = (0.05, 0.015);
pub const MOST_AFFLICTIONS: usize = 2;
/// Days to cure an affliction, at the longest and at the shortest.
pub const CURE_DAYS: (f64, f64) = (21.0, 7.0);

/// What traits, afflictions and virtues multiply, unless said otherwise.
pub const LAZY_SPEED: f64 = 0.92;
pub const LAZY_TIRING: f64 = 0.85;
pub const CURIOUS: f64 = 1.10;
pub const STUBBORN: f64 = 0.5;
/// Food parts, then points of happiness when the table is varied.
pub const GLUTTON_PARTS: f64 = 1.30;
pub const FEAST: f64 = 4.0;
pub const SOBER_PARTS: f64 = 0.85;
/// The speed of the pupils of a patient master.
pub const PATIENT: f64 = 1.15;
pub const HARDY: f64 = 1.20;
pub const METICULOUS_SPEED: f64 = 0.94;
/// Points of quality.
pub const METICULOUS_QUALITY: f64 = 4.0;
pub const OBSESSED_QUALITY: f64 = 6.0;
/// The obsessed refuse to rest one time out of three.
pub const OBSESSED_REFUSAL: f64 = 1.0 / 3.0;
/// The stress of a homesick person out of the domain.
pub const HOMESICK: f64 = 2.0;
/// Points of happiness that melancholy takes away.
pub const GLOOM: f64 = 10.0;
/// The stress of those on the cell of someone full of wrath.
pub const WRATH_AROUND: f64 = 1.10;
pub const DRUNK_DRINKS: f64 = 3.0;
pub const DRUNK_SPEED: f64 = 0.90;
pub const INSOMNIA: f64 = 0.70;
pub const DISTRUST_SPEED: f64 = 0.85;
pub const DESPAIR: f64 = 0.70;
pub const HARDENED: f64 = 0.80;
pub const INSPIRED: f64 = 1.15;
/// One face out of five on the screens of needs.
pub const A_FACE: f64 = 0.2;
/// Stress that an order given in spite of a refusal brings.
pub const INSISTING: f64 = 5.0;

/// Share of the way to the happiness aimed at that is walked in a day.
pub const HAPPINESS_PER_DAY: f64 = 0.20;
/// Happiness with nothing to eat, and what a full ration adds to it at most.
pub const EMPTY_BELLY: (f64, f64) = (30.0, 70.0);
/// Weight of a need that the rank of the domain does not make people expect.
pub const UNEXPECTED: f64 = 0.4;
/// Under this happiness, people think of leaving; from the other on, the domain draws newcomers.
pub const MISERABLE: f64 = 25.0;
pub const CONTENT: f64 = 50.0;
/// They leave after so many days of it, with this chance a day. The player is told before.
pub const LEAVE_AFTER_DAYS: f64 = 7.0;
pub const LEAVE_PER_DAY: f64 = 0.02;
/// These last ones never leave.
pub const LAST_ONES: i32 = 5;

/// Parts that someone uses in a day.
pub const FOOD_PER_DAY: f64 = 1.0;
pub const WOOD_PER_DAY: f64 = 1.0;

/// A stop of the server is made up for hour by hour, up to this.
pub const CATCH_UP_DAYS: f64 = 30.0;

// ---------- Not in the reference: to be confirmed ----------

/// Under this satisfaction, the player is told that someone lacks something.
pub const LACKING: f64 = 0.5;
/// The steps of a trade: apprentice from the first day, then these.
pub const COMPANION: f64 = 10.0;
pub const MASTER: f64 = 15.0;
/// Drinks that someone uses in a day, and what water alone gives of the need.
pub const DRINKS_PER_DAY: f64 = 1.0;
pub const WATER: f64 = 0.5;
/// A garment lasts a month; without cloth, people keep what they have on their back.
pub const CLOTHES_PER_DAY: f64 = 1.0 / 30.0;
pub const RAGS: f64 = 0.3;
/// Comfort of a bed in a tent. A bed under a roof is worth 1.
pub const TENT: f64 = 0.2;
/// What a building of its own gives to faith, care or leisure, and what a shared one gives.
pub const OWN_PLACE: f64 = 0.8;
pub const SHARED_PLACE: f64 = 0.5;
/// The first and the last month when people heat, by the calendar of the player.
pub const COLD_MONTHS: (u32, u32) = (11, 3);
/// Newcomers a day, as a share of the inhabitants while there is a lot of room; at least one.
pub const GROWTH_PER_DAY: f64 = 0.20;
/// Chance of a second trait at birth.
pub const TWO_TRAITS: f64 = 0.5;
/// Kinds of food that make a varied table for a glutton.
pub const VARIED_TABLE: usize = 3;
/// How fast a solitary person rests alone, then among this many others on the cell.
pub const ALONE_REST: f64 = 1.2;
pub const CROWD: i32 = 5;
pub const CROWDED_REST: f64 = 0.8;
/// Under this satisfaction of food or warmth, a crisis may come from hunger or cold.
pub const HUNGRY: f64 = 0.5;
/// Days at the same task that may turn into an obsession.
pub const SAME_TASK_DAYS: f64 = 14.0;
/// The level of a healer or a preacher who cures as fast as possible.
pub const GREAT_HEALER: f64 = 15.0;
/// The player is told that someone may leave after so many days of misery.
pub const WARN_AFTER_DAYS: f64 = 3.0;

// ---------- Families: agreed with the player on 2026-12-31 ----------

/// Couples form between these ages, with this difference at most and this chance a year.
pub const COUPLE_AGES: (f64, f64) = (20.0, 50.0);
pub const COUPLE_GAP: f64 = 10.0;
pub const COUPLE_PER_YEAR: f64 = 0.20;
/// Years before a widowed person may form a couple again.
pub const MOURNING_YEARS: f64 = 2.0;
pub const MOTHER_AGES: (f64, f64) = (20.0, 42.0);
pub const BIRTH_PER_YEAR: f64 = 0.25;
pub const MOST_CHILDREN: usize = 3;
pub const YEARS_BETWEEN_BIRTHS: f64 = 2.0;
/// Inhabitants for one person with a name.
pub const PEOPLE_PER_NOTABLE: i32 = 25;
/// Children come while there are fewer known people than this many times their places.
pub const ROOM_FOR_FAMILIES: f64 = 1.5;
/// Stress that a death brings to the family, then to the master or the apprentice.
pub const GRIEF: f64 = 25.0;
pub const GRIEF_AT_WORK: f64 = 10.0;
/// Days when a crisis may come from grief.
pub const GRIEF_DAYS: f64 = 30.0;
/// The player is told at these ages that a master has nobody to follow.
pub const HEIRLESS_AGES: [f64; 2] = [50.0, DEATH_FROM];
