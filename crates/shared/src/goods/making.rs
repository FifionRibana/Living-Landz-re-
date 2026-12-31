use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};

use super::{PaceRule, WEAR};
use crate::people::{Cause, Character, Why};

/// How a work is done. The order is that of the settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Encode, Decode, Serialize, Deserialize)]
pub enum Pace {
    Rushed,
    #[default]
    Normal,
    Careful,
}

impl Pace {
    pub const ALL: [Self; 3] = [Self::Rushed, Self::Normal, Self::Careful];

    pub fn rule(self) -> &'static PaceRule {
        &WEAR.pace[self as usize]
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|pace| pace.rule().slug == slug)
    }
}

/// What the quality of a work comes from. All but the levels go from 0 to 100.
#[derive(Debug, Clone, Copy)]
pub struct Making {
    pub level: f64,
    pub threshold: f64,
    pub material: f64,
    /// As it is felt. Nothing for bare hands, which count as the worst of tools.
    pub tool: Option<f64>,
    pub workshop: f64,
    pub pace: Pace,
}

impl Making {
    /// Everything ordinary but the craftsman.
    pub fn new(level: f64, threshold: f64) -> Self {
        let norm = WEAR.effect.norm;
        Self {
            level,
            threshold,
            material: norm,
            tool: Some(norm),
            workshop: norm,
            pace: Pace::Normal,
        }
    }

    /// From 0 to 100, or nothing when the level is below the threshold. `chance` is drawn between
    /// 0 and 1.
    pub fn quality(&self, character: Character, chance: f64) -> Option<f64> {
        if self.level < self.threshold {
            return None;
        }
        let points: f64 = self.causes(character).iter().map(|cause| cause.value).sum();
        let luck = (2.0 * chance - 1.0) * WEAR.quality.spread;
        Some((WEAR.effect.norm + points + luck).clamp(5.0, 100.0))
    }

    /// The worst and the best that chance can give.
    pub fn range(&self, character: Character) -> Option<(f64, f64)> {
        Some((self.quality(character, 0.0)?, self.quality(character, 1.0)?))
    }

    /// Points more or fewer than an ordinary work.
    pub fn causes(&self, character: Character) -> Vec<Cause> {
        let (rule, norm) = (&WEAR.quality, WEAR.effect.norm);
        let above = self.level - self.threshold;
        let level = rule.skill * (rule.skill_at_threshold + rule.per_level * above);
        let mut causes = vec![
            Cause { why: Why::Level, value: level - norm * (1.0 - rule.material) },
            Cause { why: Why::Material, value: rule.material * (self.material - norm) },
            Cause { why: Why::of_tool(self.tool), value: rule.tool * (self.tool.unwrap_or(0.0) - norm) },
            Cause { why: Why::Workshop, value: rule.workshop * (self.workshop - norm) },
            Cause { why: Why::Pace, value: self.pace.rule().quality },
        ];
        let points = character.qualities();
        causes.extend(points.map(|(one, value)| Cause { why: Why::Trait(one), value }));
        causes
    }
}

/// The quality of a masterwork, when this work becomes one. `chance` is drawn between 0 and 1.
pub fn masterwork(quality: f64, chance: f64) -> Option<f64> {
    let rule = &WEAR.quality;
    (quality >= rule.masterwork_from && chance < rule.masterwork_chance)
        .then(|| (quality + rule.masterwork_bonus).min(100.0))
}
