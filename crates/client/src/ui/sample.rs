//! Sample people for the showcase, with the real skills, needs and traits of `game_seed`.

use bevy::prelude::*;
use serde_json::Value;
use shared::goods::Pace;
use shared::grid::GridCell;
use shared::{BuildingTypeEnum, ProfessionEnum};
use shared::people::{
    Catalogue, Cause, Explained, Good, Link, Need, NeedRule, Skill, Stat, Stats, Trade, Trait,
    TraitRule, Why, cap,
};
use shared::combat::Severity;
use shared::protocol::combat::{Stance, WoundState};
use shared::protocol::people::{Kin, LifeEvent, Memory, PersonState, SkillState};
use shared::protocol::{
    BuildingTypeNet, ConstructionCostNet, GameDataPayload, HarvestYieldNet, ItemDefinitionNet, RecipeIngredientNet,
    RecipeNet, TranslationEntry,
};

use super::screens::Go;
use super::screens::alerts::{Alert, Worry};
use super::screens::clock;
use super::screens::facts::Person;
use super::screens::families::{Tree, grow};
use super::screens::object::{Object, used};
use super::screens::orders::Order;
use super::screens::outlook::{State, Told, pieces};
use super::screens::pages::Subject;
use super::screens::people::{LessonView, NeedLine, TradeLine, Wheel, trades};
use super::screens::sheet::{All, Cost, Hand, HandOutcome, Offer, Page, Plan};
use crate::state::resources::GameDataCache;

const DATA: &str = include_str!("../../../../tools/game_seed/data/people.json");
const LOOKUPS: &str = include_str!("../../../../tools/game_seed/data/lookups.json");
const ITEMS: &str = include_str!("../../../../tools/game_seed/data/items.json");
const RECIPES: &str = include_str!("../../../../tools/game_seed/data/recipes.json");
const BUILDINGS: &str = include_str!("../../../../tools/game_seed/data/buildings.json");
const HARVEST: &str = include_str!("../../../../tools/game_seed/data/harvest.json");
const CROPS: &str = include_str!("../../../../tools/game_seed/data/cultures.json");
const NAMES: &str = include_str!("../../../../tools/game_seed/data/translations.json");
const SENTENCES: &str = include_str!("../../../../tools/game_seed/data/encyclopedia.fr.json");

/// Everything the seed says, with its French names, as the server sends it.
pub fn game() -> GameDataCache {
    // The tables have names of their own: one object holds them all.
    let mut data = serde_json::Map::new();
    for file in [DATA, LOOKUPS, ITEMS, RECIPES, BUILDINGS, HARVEST] {
        let tables: Value = serde_json::from_str(file).expect("a file of the seed");
        data.extend(tables.as_object().cloned().unwrap_or_default());
    }
    let rows = |table: &str| {
        let rows = data.get(table).and_then(Value::as_array);
        rows.cloned().unwrap_or_default()
    };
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
    let trades = rows("profession_skills").into_iter().filter_map(|row| {
        let job = find("professions", &row["profession"])?;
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
            cure: row["cure"].as_str().and_then(Need::from_slug),
        });
    }
    for row in rows("item_needs") {
        people.goods.push(Good {
            item: find("items", &row["item"]).expect("an item").into(),
            need: Need::from_slug(&text(&row, "need")).expect("a need"),
            parts: row["amount"].as_f64().unwrap_or_default(),
            group: text(&row, "food_group"),
        });
    }
    let number = |row: &Value, key: &str| row[key].as_i64().unwrap_or_default() as i32;
    let real = |row: &Value, key: &str| row[key].as_f64().unwrap_or_default() as f32;
    // Item and quantity of each line.
    let counts = |row: &Value, key: &str| -> Vec<(i32, i32)> {
        let lines = row[key].as_array().into_iter().flatten();
        lines
            .map(|line| {
                let item = find("items", &line["item"]).expect("an item");
                (item.into(), number(line, "quantity"))
            })
            .collect()
    };
    let items = rows("items");
    let items = items.iter().map(|row| ItemDefinitionNet {
        id: number(row, "id"),
        name: text(row, "name"),
        item_type_id: find("item_types", &row["item_type"]).unwrap_or(0),
        category_id: find("resource_categories", &row["category"]),
        weight_kg: real(row, "weight_kg"),
        base_price: number(row, "base_price"),
        is_perishable: row["is_perishable"] == true,
        decay_per_day: real(row, "base_decay_rate_per_day"),
        wears: row["wear_class"].is_string(),
        is_equipable: row["is_equipable"] == true,
        equipment_slot_id: find("equipment_slots", &row["equipment_slot"]),
        is_craftable: row["is_craftable"] == true,
    });
    let items = items.collect();
    let skill = |slug: &Value| find("skills", slug).or_else(|| find("basic_skills", slug));
    let recipes = rows("recipes");
    let recipes = recipes.iter().map(|row| RecipeNet {
        id: number(row, "id"),
        name: text(row, "name"),
        result_item_id: find("items", &row["result_item"]).expect("an item").into(),
        result_quantity: number(row, "result_quantity"),
        required_skill_id: skill(&row["required_skill"]),
        required_skill_level: number(row, "required_skill_level"),
        craft_duration_seconds: number(row, "craft_duration_seconds"),
        required_building_type_id: find("building_types", &row["required_building"]),
        ingredients: counts(row, "ingredients")
            .into_iter()
            .map(|(item_id, quantity)| RecipeIngredientNet { item_id, quantity })
            .collect(),
    });
    let recipes = recipes.collect();
    let costs = rows("building_types");
    let building_types = costs.iter().map(|row| BuildingTypeNet {
        id: id(row),
        category_id: find("building_categories", &row["category"]).expect("a category"),
        construction_duration_seconds: number(row, "construction_duration_seconds"),
        buildable: BuildingTypeEnum::from_id(id(row)).is_some_and(|kind| kind.is_buildable()),
    });
    let building_types = building_types.collect();
    let construction_costs = costs.iter().flat_map(|row| {
        let costs = counts(row, "construction_costs").into_iter();
        costs.map(|(item_id, quantity)| ConstructionCostNet {
            building_type_id: number(row, "id"),
            item_id,
            quantity,
        })
    });
    let construction_costs = construction_costs.collect();
    let yields = rows("harvest_yields");
    let harvest_yields = yields.iter().map(|row| HarvestYieldNet {
        resource_specific_type_id: find("resource_specific_types", &row["resource_type"])
            .unwrap_or(0),
        result_item_id: find("items", &row["result_item"]).expect("an item").into(),
        base_quantity: number(row, "base_quantity"),
        required_profession_id: find("professions", &row["required_profession"]),
        skill_id: skill(&row["skill"]),
        duration_seconds: number(row, "duration_seconds"),
    });
    let harvest_yields = harvest_yields.collect();
    let mut translations = vec![];
    for (table, kind) in [
        ("basic_skills", "skill"),
        ("skills", "skill"),
        ("skill_families", "skill_family"),
        ("needs", "need"),
        ("traits", "trait"),
        ("topics", "world"),
    ] {
        translations.extend(rows(table).iter().map(|row| TranslationEntry {
            entity_type: kind.into(),
            entity_id: id(row).into(),
            language_id: 1,
            field: "name".into(),
            value: text(row, "name_fr"),
        }));
    }
    let mut plants: Value = serde_json::from_str(CROPS).expect("cultures.json");
    for list in ["crops", "orchards"] {
        for row in plants[list].as_array_mut().expect("a list") {
            row["params"] = row.clone();
            row["item"] = find("items", &row["item"]).expect("an item").into();
            if list == "crops" {
                translations.push(TranslationEntry {
                    entity_type: "crop".into(),
                    entity_id: id(row).into(),
                    language_id: 1,
                    field: "name".into(),
                    value: text(row, "name_fr"),
                });
            }
        }
    }
    let farming = serde_json::from_value(plants).expect("the crops of the catalogue");
    let names: Value = serde_json::from_str(NAMES).expect("translations.json");
    let sentences: Value = serde_json::from_str(SENTENCES).expect("encyclopedia.fr.json");
    let mut add = |kind: &str, table: &str, field: &str, slug: &String, value: &Value| {
        let slug = Value::from(slug.as_str());
        if let (Some(id), Some(value)) = (find(table, &slug), value.as_str()) {
            translations.push(TranslationEntry {
                entity_type: kind.into(),
                entity_id: id.into(),
                language_id: 1,
                field: field.into(),
                value: value.into(),
            });
        }
    };
    for (kind, table) in [
        ("item", "items"),
        ("recipe", "recipes"),
        ("building_type", "building_types"),
        ("resource_category", "resource_categories"),
    ] {
        for (slug, words) in names[kind].as_object().into_iter().flatten() {
            add(kind, table, "name", slug, &words["name"]["fr"]);
        }
    }
    for (key, kind, table) in [
        ("stat", "stat", "stats"),
        ("family", "skill_family", "skill_families"),
        ("fundamental", "skill", "basic_skills"),
        ("skill", "skill", "skills"),
        ("profession", "profession", "professions"),
        ("need", "need", "needs"),
        ("stress", "stress", "stress_levels"),
        ("world", "world", "topics"),
    ] {
        for (slug, sentence) in sentences[key].as_object().into_iter().flatten() {
            add(kind, table, "summary", slug, sentence);
        }
    }
    let mut game = GameDataCache::default();
    game.load_from_payload(GameDataPayload {
        items,
        recipes,
        building_types,
        construction_costs,
        harvest_yields,
        tree_species: vec![],
        people,
        farming,
        translations,
        dev_mode: false,
        speed_factor: 1,
        season_shift: 0.0,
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
        wound: (i == 4).then(|| WoundState {
            severity: Severity::Light,
            cause: "wolf".into(),
            heals_in: 200_000,
            healer: Some("Aude".into()),
        }),
        stance: Stance::default(),
        story: vec![
            Memory {
                at: clock_at(3),
                event: LifeEvent::Crisis(Trait::Melancholy),
            },
            Memory {
                at: clock_at(1),
                event: LifeEvent::Fight { foe: "wolf".into(), count: 2, won: true, wound: Severity::Light },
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
        skill: around,
        name: name(around),
        family: skill.family.zip(family),
        level: known.level,
        cap: known.cap,
        stats: skill
            .stats
            .iter()
            .map(|stat| (*stat, state.stats.get(*stat)))
            .collect(),
        makes: makes.map(|(name, level)| (1, name.into(), level)).to_vec(),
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

pub fn cost(name: &str, need: i32, have: i32) -> Cost {
    Cost {
        item: 1,
        name: name.into(),
        need,
        have,
    }
}

/// An object with its stars, its hexagons and its history.
pub fn object(name: &str, quality: f32, condition: f32) -> Object {
    Object {
        name: name.into(),
        quality,
        condition: Some(condition),
        best: Some(84),
        maker: Some("Aude Meunier".into()),
        made_on: Some("3 décembre".into()),
        changes: used(true, quality.into(), condition.into()),
        quantity: 1,
        made_of: "Lingot de fer 62 · Bois 50".into(),
        ..default()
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
        refused: None,
        order,
        name: "Haches".into(),
        about: Subject::Item(1),
        image: None,
        time: None,
        costs: vec![cost("Fer", 4, 12), cost("Bois", 2, 24)],
        room: None,
        locked: None,
    };
    let plan = Plan {
        name: "Haches × 6".into(),
        about: Subject::Item(1),
        icon: "production",
        hands: hands.collect(),
        together: Some(All {
            time: "1 h".into(),
            quality: Some((
                "3 à 3,5 étoiles".into(),
                "Par rapport à un ouvrage ordinaire (50) :\n+13  Niveau · +4  Matières · −3  Outil".into(),
            )),
            refusal: 0,
        }),
        asks: Some((Pace::Normal, 2)),
    };
    (Page::Work(order), offer, plan)
}

/// The family of the third person of the sample, dead and children included.
pub fn family(game: &GameDataCache, people: &[Person]) -> Option<Tree> {
    let kin = |id: u64, name: &str, age: f64, parents: Option<(u64, u64)>, partner| Kin {
        id,
        first_name: name.into(),
        last_name: String::new(),
        avatar_url: None,
        age,
        dead: false,
        father: parents.map(|two| two.0),
        mother: parents.map(|two| two.1),
        partner,
        stats: Stats { vigor: 8 + (id % 7) as i32, presence: 16, ..Stats::all(12) },
        traits: vec![],
    };
    let named = |id: usize, age, parents, partner| {
        kin(id as u64, &people[id].first_name, age, parents, partner)
    };
    let families = [
        Kin { dead: true, ..kin(20, "Harald", 71.0, None, Some(21)) },
        kin(21, "Sigrid", 68.0, None, Some(20)),
        named(1, 45.0, Some((20, 21)), None),
        Kin {
            traits: vec![(Trait::CarryingVoice, Some(20)), (Trait::Patient, None)],
            ..named(2, 41.0, Some((20, 21)), Some(3))
        },
        named(3, 39.0, Some((22, 23)), Some(2)),
        kin(22, "Gautier", 66.0, None, Some(23)),
        kin(23, "Sibylle", 62.0, None, Some(22)),
        named(4, 20.0, Some((2, 3)), None),
        kin(24, "Perrin", 17.0, Some((2, 3)), None),
        kin(25, "Blanche", 4.0, Some((2, 3)), None),
    ];
    let trait_name = |one: Trait| {
        let id = game.people.trait_rule(one).map(|rule| rule.id);
        id.and_then(|id| game.name("trait", id.into(), 1)).unwrap_or_default()
    };
    grow(&families, 2, trait_name, |kin| {
        let person = people.iter().find(|one| one.id == kin.id);
        let face = person.unwrap_or(&people[(kin.id % 5) as usize]).face.clone();
        (face, person.map(|one| one.job_name().to_owned()))
    })
}

pub fn alerts() -> Vec<Alert> {
    let roofs = "Le pire : Forge, état 18 sur 100. On y vit et on y travaille moins bien.";
    let food = "Dans les trois jours : Pommes 85, Viande 8.";
    let pack = Alert {
        worry: Worry::Raid(GridCell { q: 0, r: 0 }),
        count: 1,
        title: "Une meute tourne autour de la bergerie".into(),
        text: "Perdus cette nuit : 3. Il en reste 37.".into(),
        go: Go::Pile(0),
    };
    vec![
        pack,
        Alert::new(Worry::Leaking, 3, roofs.into(), Go::Pile(0)),
        Alert::new(Worry::Food, 2, food.into(), Go::Pile(0)),
    ]
}
