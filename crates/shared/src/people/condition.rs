use super::{Character, Stats, Surroundings, Trait};
use super::settings::*;

/// How someone is: three measures from 0 to 100.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Condition {
    pub happiness: f64,
    pub fatigue: f64,
    pub stress: f64,
    /// Stopped to rest, until really rested.
    pub resting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StressLevel {
    Calm,
    Tense,
    Worn,
    Crisis,
}

impl StressLevel {
    pub fn of(stress: f64) -> Self {
        match stress {
            s if s < 40.0 => Self::Calm,
            s if s < 60.0 => Self::Tense,
            s if s < CRISIS => Self::Worn,
            _ => Self::Crisis,
        }
    }

    pub fn speed(self) -> f64 {
        match self {
            Self::Calm => 1.0,
            Self::Tense => 0.85,
            Self::Worn | Self::Crisis => 0.7,
        }
    }

    /// Chance of refusing an order.
    pub fn refusal(self, character: Character) -> f64 {
        match self {
            Self::Calm | Self::Tense => 0.0,
            Self::Worn if character.has(Trait::Resolute) => 0.0,
            Self::Worn => 0.2,
            Self::Crisis => 0.5,
        }
    }
}

/// Nothing above 50, 30 % slower at 25, 60 % slower at 0.
fn mood_speed(happiness: f64) -> f64 {
    if happiness >= 50.0 {
        1.0
    } else if happiness >= 25.0 {
        0.7 + 0.3 * (happiness - 25.0) / 25.0
    } else {
        0.4 + 0.3 * happiness / 25.0
    }
}

impl Condition {
    /// Happy and rested.
    pub const FINE: Self = Self { happiness: 100.0, fatigue: 0.0, stress: 0.0, resting: false };

    /// What is left of someone's speed at work: the worst of mood and stress, never both.
    pub fn speed(&self) -> f64 {
        let tired = if self.fatigue > EXHAUSTED.0 { EXHAUSTED.1 } else { 1.0 };
        mood_speed(self.happiness).min(StressLevel::of(self.stress).speed()) * tired
    }

    /// Whether they stop by themselves, or are not rested yet.
    pub fn needs_rest(&self) -> bool {
        if self.resting {
            self.fatigue > REST_UNTIL.0 || self.stress > REST_UNTIL.1
        } else {
            self.fatigue >= REST_FROM.0 || self.stress >= REST_FROM.1
        }
    }

    /// Hours pass, at work or not. Gives how many were spent in crisis.
    pub fn pass(&mut self, hours: f64, works: bool, now: &Stats, around: &Surroundings) -> f64 {
        let before = self.stress;
        let change;
        if works {
            let tiring = TIRING * around.character.tiring();
            self.fatigue += hours * tiring * (1.5 - f64::from(now.vigor) / 20.0);
            let mood = match self.happiness {
                h if h < 25.0 => 1.6,
                h if h < 50.0 => 1.25,
                _ => 1.0,
            };
            change = STRESSING * burden(now, around) * mood;
        } else {
            self.fatigue -= hours * recovery(now, around);
            change = -calming(self.happiness, now, around);
        }
        self.stress += hours * change;
        self.fatigue = self.fatigue.clamp(0.0, 100.0);
        self.stress = self.stress.clamp(0.0, 100.0);
        let to_crisis = ((CRISIS - before) / change).clamp(0.0, hours);
        if works { hours - to_crisis } else { to_crisis }
    }

    /// An event weighs on them.
    pub fn shock(&mut self, points: f64, now: &Stats, around: &Surroundings) {
        self.stress = (self.stress + points * burden(now, around)).clamp(0.0, 100.0);
    }

    /// Hours of rest until they start again by themselves.
    pub fn rest_hours(&self, now: &Stats, around: &Surroundings) -> f64 {
        let tired = (self.fatigue - REST_UNTIL.0) / recovery(now, around);
        let stressed = (self.stress - REST_UNTIL.1) / calming(self.happiness, now, around);
        tired.max(stressed).max(0.0)
    }
}

/// Will protects.
fn burden(now: &Stats, around: &Surroundings) -> f64 {
    (1.5 - f64::from(now.will) / 20.0) * around.burden()
}

fn recovery(now: &Stats, around: &Surroundings) -> f64 {
    RECOVERY * (0.75 + f64::from(now.vigor) / 40.0) * around.recovery()
}

fn calming(happiness: f64, now: &Stats, around: &Surroundings) -> f64 {
    let places = if around.soothed { 1.5 } else { 1.0 };
    CALMING * (0.75 + f64::from(now.will) / 40.0) * (0.5 + happiness / 100.0) * places * around.rest()
}
