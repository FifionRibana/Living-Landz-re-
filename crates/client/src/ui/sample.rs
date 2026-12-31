//! Sample people for the showcase, with the real skills, needs and traits of `game_seed`.

use bevy::prelude::*;
use serde_json::Value;
use shared::ProfessionEnum;
use shared::people::{
    Catalogue, Cause, Explained, Link, Need, NeedRule, Skill, Stat, Stats, Trade, Trait, TraitRule,
    Why, cap,
};
use shared::protocol::people::{LifeEvent, Memory, PersonState, SkillState};
use shared::protocol::{GameDataPayload, TranslationEntry};

use super::screens::clock;
use super::screens::facts::Person;
use super::screens::orders::Order;
use super::screens::outlook::{State, Told, pieces};
use super::screens::people::{LessonView, NeedLine, TradeLine, Wheel, trades};
use super::screens::sheet::{Hand, HandOutcome, Offer, Page, Plan};
use crate::state::resources::GameDataCache;

const DATA: &str = include_str!("../../../../tools/game_seed/data/people.json");
const LOOKUPS: &str = include_str!("../../../../tools/game_seed/data/lookups.json");

/// Skills, needs, traits and their French names.
pub fn game() -> GameDataCache {
    let data: Value = serde_json::from_str(DATA).expect("people.json");
    let rows = |table: &str| data[table].as_array().cloned().unwrap_or_default();
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or_default().to_owned();
    let id = |row: &Value| row["id"].as_i64().unwrap_or_default() as i16;
    let find =
        |table: &str, slug: &Value| rows(table).iter().find(|row| row["slug"] == *slug).map(id);
    let skills = rows("basic_skills")
        .into_iter()
        .chain(rows("skills"))
        .map(|row| Skill {
            id: id(&row),
            slug: text(&row, "slug"),
            family: find("skill_families", &row["family"]),
            stats: row["stats"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|stat| Stat::from_slug(stat.as_str()?))
                .collect(),
            base: find("basic_skills", &row["base"]),
        });
    let links = rows("skill_links").into_iter().filter_map(|row| {
        let link = Link::from_slug(row["strength"].as_str()?)?;
        Some((find("skills", &row["a"])?, find("skills", &row["b"])?, link))
    });
    let jobs: Value = serde_json::from_str(LOOKUPS).expect("lookups.json");
    let trades = rows("profession_skills").into_iter().filter_map(|row| {
        let mut jobs = jobs["professions"].as_array()?.iter();
        let job = jobs.find(|job| job["slug"] == row["profession"]).map(id)?;
        let skill = |slug| find("skills", slug).or_else(|| find("basic_skills", slug));
        let (main, second) = (skill(&row["main"]), skill(&row["second"]));
        Some((job, Trade { main, second }))
    });
    let mut people = Catalogue::new(skills, links, trades);
    for row in rows("needs") {
        people.needs.push(NeedRule {
            id: id(&row),
            need: Need::from_slug(&text(&row, "slug")).expect("a need"),
            weight: row["weight"].as_f64().unwrap_or_default(),
            expected_from: row["expected_from"].as_i64().unwrap_or_default() as i16,
        });
    }
    for row in rows("traits") {
        let kind = Trait::from_slug(&text(&row, "slug")).expect("a trait");
        people.traits.push(TraitRule {
            id: id(&row),
            kind,
            cure: None,
        });
    }
    let mut translations = vec![];
    for (table, kind) in [
        ("basic_skills", "skill"),
        ("skills", "skill"),
        ("skill_families", "skill_family"),
        ("needs", "need"),
        ("traits", "trait"),
    ] {
        translations.extend(rows(table).iter().map(|row| TranslationEntry {
            entity_type: kind.into(),
            entity_id: id(row).into(),
            language_id: 1,
            field: "name".into(),
            value: text(row, "name_fr"),
        }));
    }
    let mut game = GameDataCache::default();
    game.load_from_payload(GameDataPayload {
        items: vec![],
        recipes: vec![],
        construction_costs: vec![],
        harvest_yields: vec![],
        tree_species: vec![],
        people,
        translations,
        dev_mode: false,
        speed_factor: 1,
    });
    game
}

fn because(value: f64, causes: &[(Why, f64)]) -> Explained {
    Explained {
        value,
        causes: causes
            .iter()
            .map(|&(why, value)| Cause { why, value })
            .collect(),
    }
}

/// The state of the person number `i`. One in three is tired, one in four is worn out.
pub fn state(game: &GameDataCache, i: usize, job: ProfessionEnum) -> State {
    let stat = |n: usize| 8 + ((i * 7 + n * 5) % 9) as i32;
    let mut stats = Stats::all(0);
    stats.vigor = stat(0) + 1;
    stats.dexterity = stat(1);
    stats.perception = stat(2);
    stats.mind = stat(3);
    stats.will = stat(4);
    stats.presence = stat(5);
    let main = game.people.trade(job.to_id()).main;
    let mut skills: Vec<SkillState> = game
        .people
        .skills
        .values()
        .map(|skill| {
            let near = main.map_or(&[][..], |main| game.people.links(main));
            let level = match skill.id {
                id if Some(id) == main => 6.0 + (i * 5 % 8) as f32,
                id if near.iter().any(|(other, _)| *other == id) => 3.0,
                id => ((id as usize * 3 + i) % 3) as f32,
            };
            let cap = cap(skill, &stats) as f32;
            SkillState {
                skill: skill.id,
                level: level.min(cap),
                cap,
            }
        })
        .collect();
    skills.sort_by_key(|skill| skill.skill);
    let stress = if i % 4 == 0 {
        72.0
    } else {
        12.0 + i as f64 * 5.0
    };
    let fatigue = if i % 3 == 0 {
        84.0
    } else {
        15.0 + i as f64 * 6.0
    };
    let shares = [
        1.0,
        0.9,
        if i % 4 == 0 { 0.0 } else { 0.8 },
        0.6,
        0.7,
        0.5,
        0.3,
        0.4,
    ];
    let lacks = if i % 4 == 0 {
        vec![Need::Housing, Need::Care, Need::Leisure]
    } else {
        vec![]
    };
    let from = PersonState {
        unit_id: i as u64,
        age: 24.0 + i as f64 * 3.0,
        stats,
        skills,
        traits: if i % 4 == 0 {
            vec![Trait::Stubborn, Trait::Sociable, Trait::Melancholy]
        } else {
            vec![Trait::Hardy]
        },
        needs: Need::ALL.into_iter().zip(shares).collect(),
        lacks,
        happiness: because(
            if i % 4 == 0 { 41.0 } else { 68.0 },
            &[
                (Why::Need(Need::Housing), -20.0),
                (Why::Need(Need::Food), 25.0),
                (Why::Settler, 5.0),
            ],
        ),
        aimed: Some(52.0),
        stress: because(
            stress,
            &[(Why::Work, 6.0), (Why::Will, -2.0), (Why::Mood, 1.0)],
        ),
        works: true,
        fatigue,
        resting: false,
        speed: because(
            87.0,
            &[(Why::Fatigue, -12.0), (Why::Level, 9.0), (Why::Mood, -4.0)],
        ),
        at_skill: main.unwrap_or(103),
        story: vec![
            Memory {
                at: clock_at(3),
                event: LifeEvent::Crisis(Trait::Melancholy),
            },
            Memory {
                at: clock_at(41),
                event: LifeEvent::Trade(job),
            },
            Memory {
                at: clock_at(90),
                event: LifeEvent::Arrival,
            },
        ],
    };
    State::read(&from, game)
}

fn clock_at(days_ago: u64) -> u64 {
    1_798_300_000 - days_ago * 86_400
}

pub fn wheel(game: &GameDataCache, people: &[Person], chosen: usize) -> Option<Wheel> {
    let state = people[chosen].state.as_deref()?;
    let around = state.at_skill;
    let skill = game.people.skills.get(&around)?;
    let known = state.skill(around);
    let name = |id: i16| game.name("skill", id.into(), 1).unwrap_or_default();
    let family = skill
        .family
        .and_then(|id| game.name("skill_family", id.into(), 1));
    let makes = [
        ("Clous", 0),
        ("Outils simples", 2),
        ("Haches", 5),
        ("Épée", 9),
        ("Armure", 13),
    ];
    let gestures = ["pelle", "pousse", "maison", "marteau", "bouclier"];
    let mut basics: Vec<i16> = game.people.basics().map(|skill| skill.id).collect();
    basics.sort();
    Some(Wheel {
        pieces: pieces(game, state, around),
        name: name(around),
        family: family.unwrap_or_default(),
        level: known.level,
        cap: known.cap,
        stats: skill
            .stats
            .iter()
            .map(|stat| (*stat, state.stats.get(*stat)))
            .collect(),
        makes: makes.map(|(name, level)| (name.into(), level)).to_vec(),
        strongest: people
            .iter()
            .take(3)
            .zip([14, 9, 6])
            .map(|(one, level)| (one.id, one.first_name.clone(), one.face.clone(), level))
            .collect(),
        gestures: gestures
            .into_iter()
            .zip(basics)
            .map(|(icon, id)| (icon, name(id), state.skill(id).level as i32))
            .collect(),
    })
}

pub fn needs() -> Vec<NeedLine> {
    let line =
        |need, items: &[(&str, &str)], all: &str, lasts: Option<(&str, bool)>, had, happiness| {
            NeedLine {
                need,
                basic: !matches!(need, Need::Faith | Need::Care | Need::Leisure),
                items: items
                    .iter()
                    .map(|(name, count)| ((*name).into(), (*count).into()))
                    .collect(),
                all: all.into(),
                lasts: lasts.map(|(time, short)| (time.into(), short)),
                satisfaction: had,
                happiness,
            }
        };
    vec![
        line(
            Need::Food,
            &[
                ("Pain", "31"),
                ("Ragoût", "12"),
                ("Fromage", "7"),
                ("Pommes", "5"),
            ],
            "42 parts",
            Some(("9 j", false)),
            Some(4.5),
            22,
        ),
        line(
            Need::Drink,
            &[("Bière", "40")],
            "40 boissons",
            Some(("2 j", true)),
            Some(4.0),
            8,
        ),
        line(Need::Housing, &[], "42 pour 36 lits", None, Some(3.5), 14),
        line(
            Need::Clothing,
            &[("Tunique", "0,3")],
            "0,3 vêtement",
            Some(("60 j", false)),
            Some(3.0),
            5,
        ),
        line(
            Need::Warmth,
            &[("Bois", "14")],
            "14 bûches",
            Some(("12 j", false)),
            Some(4.0),
            8,
        ),
        line(Need::Faith, &[], "", None, Some(2.5), 3),
        line(Need::Care, &[], "", None, Some(0.0), -7),
        line(Need::Leisure, &[], "", None, None, 0),
    ]
}

pub fn trade_lines(game: &GameDataCache, person: &Person) -> Vec<TradeLine> {
    let (all, open) = trades(person.job);
    let state = person.state.as_deref();
    all.into_iter()
        .enumerate()
        .map(|(i, trade)| {
            let main = game.people.trade(trade.to_id()).main;
            let skill = main.and_then(|id| game.people.skills.get(&id));
            TradeLine {
                trade,
                open: i < open,
                cap: state
                    .zip(skill)
                    .map(|(state, skill)| state.skill(skill.id).cap as i32),
                stat: state
                    .zip(skill)
                    .map(|(state, skill)| (skill.stats[0], state.stats.get(skill.stats[0]))),
                master: i == 0 || i == 3,
            }
        })
        .collect()
}

pub fn lesson() -> LessonView {
    LessonView {
        master: Some(("Jean-Michel".into(), 13, "3 j".into())),
        alone: "4 j".into(),
        steps: ["30 déc.".into(), clock::date(clock_at(0) + 58 * 86_400)],
    }
}

/// Four people before an order: two chosen, one below the level, one worn out.
pub fn plan(people: &[Person]) -> (Page, Offer, Plan) {
    let told = |value, why: &str| Told {
        value,
        why: why.into(),
    };
    let outcome = |i: usize| HandOutcome {
        time: ["2 h", "3 h", "4 h", "3 h"][i].into(),
        speed: told(
            [112, 80, 45, 70][i],
            "Par rapport à un artisan\n+12\u{a0}%  Niveau",
        ),
        quality: (i != 2).then(|| told([64, 41, 0, 52][i], "La qualité vient de\n+40  Niveau")),
        too_low: (i == 2).then(|| "Niveau 2,4, il faut 5".into()),
        tired: i == 1,
        refusal: if i == 3 { 15 } else { 0 },
    };
    let hands = people.iter().take(4).enumerate().map(|(i, person)| Hand {
        id: person.id,
        name: person.first_name.clone(),
        face: person.face.clone(),
        chosen: i < 2,
        outcome: Some(outcome(i)),
    });
    let order = Order::Craft(1);
    let offer = Offer {
        order,
        name: "Haches".into(),
        image: None,
        time: None,
        costs: vec![("Fer".into(), 4, 12), ("Bois".into(), 2, 24)],
    };
    let plan = Plan {
        name: "Haches × 6".into(),
        icon: "production",
        hands: hands.collect(),
        together: Some(("1 h".into(), Some(64), 0)),
    };
    (Page::Work(order), offer, plan)
}
