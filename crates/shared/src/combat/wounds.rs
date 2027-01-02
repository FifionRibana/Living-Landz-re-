use super::*;

/// What is left of a fight, for one of those who were in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aftermath {
    Dead,
    /// The days it takes to heal.
    Wounded(Severity, u32),
}

/// `spared`: a duel, or the character of a player. They are badly wounded at worst.
pub fn aftermath(one: &Fighter, healer: bool, spared: bool, dice: &mut Dice) -> Aftermath {
    let down = &COMBAT.down;
    if one.life <= 0 && !spared {
        let base = if healer { down.dies } else { down.dies_alone };
        let too_hard = f64::from(one.life) < TOO_HARD * f64::from(one.max_life);
        let beaten = if too_hard { down.beaten_too_hard } else { 0.0 };
        if dice.roll() < base + (down.per_vigor * above(one.stats.vigor) + beaten) {
            return Aftermath::Dead;
        }
    }
    let lost = if one.life > 0 { 1.0 - one.health() } else { 1.0 };
    let wound = COMBAT.wounds.iter().rfind(|wound| wound.lost_from <= lost).unwrap();
    let days = wound.days / if healer { down.healer_speed } else { 1.0 };
    Aftermath::Wounded(wound.slug, days.round_ties_even() as u32)
}
