use std::collections::HashMap;

use super::settings::*;
use super::{Catalogue, Character, Link, Skill, Stats, Trade, global_level};

/// Hours of practice by skill. The level is deduced from them and never kept.
pub type Hours = HashMap<i16, f64>;

pub fn level(hours: f64) -> f64 {
    (TOP_LEVEL * (hours.max(0.0) / HOURS_AT_TOP).powf(1.0 / LEVEL_POWER as f64)).min(TOP_LEVEL)
}

pub fn hours_for(level: f64) -> f64 {
    HOURS_AT_TOP * (level / TOP_LEVEL).powi(LEVEL_POWER)
}

/// How gifted someone is for a skill, on the scale of the statistics.
pub fn talent(skill: &Skill, stats: &Stats) -> f64 {
    let weights: &[f64] = if skill.stats.len() == 3 { &[0.5, 0.3, 0.2] } else { &[0.6, 0.4] };
    skill
        .stats
        .iter()
        .zip(weights)
        .map(|(stat, weight)| f64::from(stats.get(*stat)) * weight)
        .sum()
}

/// The highest level someone can reach. Always with the statistics of birth: age slows people
/// down, it unlearns nothing.
pub fn cap(skill: &Skill, birth: &Stats) -> f64 {
    // The products are not exact: 7.5 may come as 7.499999…
    let exact = (talent(skill, birth) * 10.0).round() / 10.0;
    (4.0 + exact).round_ties_even().clamp(8.0, TOP_LEVEL)
}

/// Someone about to practise.
#[derive(Debug, Clone, Copy)]
pub struct Learner {
    pub birth: Stats,
    /// At their age.
    pub now: Stats,
    pub trade: Trade,
    pub character: Character,
}

#[derive(Debug, Clone, Copy)]
pub struct Master {
    pub presence: i32,
    pub level: f64,
    /// Has the trait of the patient.
    pub patient: bool,
}

/// What a master adds to the speed of learning; less and less up to level 16.
pub fn mentoring(master: Option<Master>, pupil: &Stats, pupil_level: f64) -> f64 {
    match master {
        Some(master) if master.level >= pupil_level + MASTER_LEAD => {
            let bond = f64::from(master.presence) * f64::from(pupil.mind) / 196.0;
            (MASTER_BONUS * bond).min(MASTER_BONUS)
                * (1.0 - pupil_level / MASTER_USELESS_LEVEL).max(0.0)
        }
        _ => 0.0,
    }
}

/// Hours spent practising a skill: it grows, and so do its basic gesture and its neighbours.
pub fn learn(
    catalogue: &Catalogue,
    known: &mut Hours,
    skill: &Skill,
    spent: f64,
    learner: &Learner,
    master: Option<Master>,
) {
    let start = skill.base.map_or(0.0, |base| {
        hours_for(level(known.get(&base).copied().unwrap_or(0.0)) / 2.0)
    });
    let current = level(*known.entry(skill.id).or_insert(start));
    let trade = learner.trade;
    let place = if trade.main == Some(skill.id) {
        1.0
    } else if trade.second == Some(skill.id) {
        SECOND_SKILL
    } else {
        OUTSIDE_TRADE
    };
    let taught = mentoring(master, &learner.now, current);
    let patience =
        if taught > 0.0 && master.is_some_and(|one| one.patient) { PATIENT } else { 1.0 };
    let speed = (0.6 + 0.04 * talent(skill, &learner.now))
        * (0.7 + 0.03 * f64::from(learner.now.mind))
        * (1.0 + taught)
        * patience
        * learner.character.learning(place == OUTSIDE_TRADE)
        * place;
    let gained = spent * speed;

    let mut add = |id: i16, hours: f64| {
        if let Some(skill) = catalogue.skills.get(&id) {
            let top = hours_for(cap(skill, &learner.birth));
            let known = known.entry(id).or_insert(0.0);
            *known = (known.max(0.0) + hours).min(top);
        }
    };
    add(skill.id, gained);
    if let Some(base) = skill.base {
        add(base, gained * BASIC_SHARE);
    }
    for (neighbour, link) in catalogue.links(skill.id) {
        add(*neighbour, gained * link.share());
    }
}

/// Real days until each of these levels, practising so many hours a day. Nothing for a level out
/// of reach, or further than a life at work.
pub fn days_to<const N: usize>(
    catalogue: &Catalogue,
    known: &Hours,
    skill: &Skill,
    learner: &Learner,
    age: f64,
    hours_a_day: f64,
    master: Option<Master>,
    levels: [f64; N],
) -> [Option<f64>; N] {
    let mut known = known.clone();
    let reached = |known: &Hours| {
        let now = level(known.get(&skill.id).copied().unwrap_or(0.0));
        levels.map(|wanted| now >= wanted - 1e-9)
    };
    let top = cap(skill, &learner.birth);
    let mut days = reached(&known).map(|there| there.then_some(0.0));
    for day in 1..=(WORKING_YEARS * DAYS_PER_YEAR) as i32 {
        if levels.iter().zip(&days).all(|(wanted, found)| found.is_some() || *wanted > top) {
            break;
        }
        let day = f64::from(day);
        let learner = Learner { now: learner.birth.at_age(age + day / DAYS_PER_YEAR), ..*learner };
        learn(catalogue, &mut known, skill, hours_a_day, &learner, master);
        for (found, there) in days.iter_mut().zip(reached(&known)) {
            *found = found.or(there.then_some(day));
        }
    }
    days
}

/// The skills that an hour of this one keeps from being forgotten.
pub fn kept_alive(catalogue: &Catalogue, skill: &Skill) -> Vec<i16> {
    let strong = catalogue.links(skill.id).iter().filter(|(_, link)| *link == Link::Strong);
    [skill.id].into_iter().chain(skill.base).chain(strong.map(|(id, _)| *id)).collect()
}

/// `best`: the most hours ever reached. `idle`: days since the last practice. `apply`: days that
/// have just gone by. `pace`: 1 for an ordinary person.
pub fn forget(hours: f64, best: f64, idle: f64, apply: f64, pace: f64) -> f64 {
    let lost = apply.min((idle - FORGET_AFTER_DAYS).max(0.0));
    let floor = hours_for(level(best) * FORGET_FLOOR);
    hours.min(floor).max(hours - lost * FORGET_HOURS_PER_DAY * pace)
}

/// Any adult can dig, gather, build, transform and defend a little.
pub fn with_basics(catalogue: &Catalogue, known: &mut Hours) {
    for skill in catalogue.basics() {
        let hours = known.entry(skill.id).or_insert(0.0);
        *hours = hours.max(hours_for(BASIC_LEVEL));
    }
}

/// The level that counts at work: what one knows, or half the basic gesture, or the experience
/// of life.
pub fn knowledge(known: &Hours, skill: &Skill, birth: &Stats, age: f64) -> f64 {
    let of = |id: i16| level(known.get(&id).copied().unwrap_or(0.0));
    let basic = skill.base.map_or(0.0, |base| of(base) / 2.0);
    of(skill.id).max(basic).max(global_level(age) / 4.0).min(cap(skill, birth))
}
