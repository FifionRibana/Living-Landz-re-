//! A field, in the sheet of its cell: how far it is, what it will give and why, what comes next.

use std::collections::HashSet;

use bevy::prelude::*;
use shared::farming::*;
use shared::grid::{GridCell, GridConfig};
use shared::protocol::messages::Protection;
use shared::wildlife::{FENCE_WOOD_PER_CELL, Ground, damage};

use super::facts::{Facts, now};
use super::fields::{USUAL_LEVEL, climate_at, farming_level, thousands};
use super::frame::*;
use super::orders::Order;
use super::sheet::{Cost, Page, cost, price};
use super::{Go, clock};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

/// Causes shown, and the least effect worth a word.
const CAUSES: usize = 3;
const LEAST_EFFECT: f64 = 0.01;
/// How many animals, for an example.
const HERD: u16 = 6;

#[derive(Clone, PartialEq)]
pub struct FieldSheet {
    /// Its stage, or what it waits for.
    pub stage: String,
    /// In percent, while it grows or rests.
    pub grown: Option<u32>,
    pub left: Option<String>,
    pub soil: i32,
    /// The expected harvest, with its causes.
    pub harvest: Option<(String, Vec<String>)>,
    /// Of an orchard.
    pub months: Option<String>,
    /// What comes next, in order; nothing for an orchard, which stays.
    pub rotation: Option<Vec<String>>,
    pub now: String,
    pub fence: Fence,
    /// What may be added to the rotation, a rest first. Only while choosing.
    pub choices: Vec<(i16, String)>,
}

#[derive(Clone, PartialEq)]
pub enum Fence {
    Stands,
    /// What it takes around the whole field, and what it would stop here.
    Possible { cost: Option<Cost>, why: String },
}

/// The fence of the field, or what one would bring: said before it is paid for.
fn fence(facts: &Facts, cell: &GridCell) -> Option<Fence> {
    let first = facts.world.field(cell)?;
    let (mut cells, mut seen) = (vec![*cell], HashSet::from([*cell]));
    let (mut open, mut done) = (0, 0);
    while let Some(here) = cells.get(done).copied() {
        open += i32::from(facts.world.field(&here).is_some_and(|field| !field.fenced));
        let next = here.neighbors().into_iter();
        let of_it = |cell: &GridCell| facts.world.field(cell).is_some_and(|field| field.is_same_field(first));
        cells.extend(next.filter(|cell| of_it(cell) && seen.insert(*cell)));
        done += 1;
    }
    if open == 0 {
        return Some(Fence::Stands);
    }
    let orchard = first.crop.is_some_and(|id| matches!(facts.game.farming.plant(id), Some(Plant::Orchard(_))));
    let ground = match orchard {
        true if first.age_days < FARMING.orchard_first_days => Ground::YoungOrchard,
        true => Ground::Orchard,
        _ if shared::farming::stage(first.growth) == Stage::Ripe => Ground::RipeField,
        _ => Ground::GreenField,
    };
    // Those it stops that eat the most here.
    let eaters = [("redDeer", Key::DeerEat), ("boar", Key::BoarsEat)];
    let (most, words) = eaters
        .map(|(slug, words)| (damage(slug, HERD, ground), words))
        .into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    let why = if most > 0.0 { words.with((most * 100.0).round()) } else { Key::NothingToFear.into() };
    Some(Fence::Possible { cost: facts.wood().map(|wood| cost(facts, wood, open * FENCE_WOOD_PER_CELL, 0.0)), why })
}

fn name(facts: &Facts, id: i16) -> String {
    if id == 0 { Key::RestItself.into() } else { facts.plant_name(id) }
}

pub fn read(facts: &Facts, grid: &GridConfig, cell: &GridCell, choosing: bool) -> Option<FieldSheet> {
    let farming = &facts.game.farming;
    let mut field = facts.world.field(cell)?.clone();
    let climate = climate_at(facts, grid, cell);
    let plant = field.crop.and_then(|id| farming.plant(id));
    field.pass(plant, &climate, ((now() as f64 - field.computed_at) / 86_400.0).max(0.0));

    let task = field.task(plant, &climate);
    let stage = match (field.state, plant) {
        (_, None) => Key::Resting,
        (FieldState::Marked, Some(Plant::Orchard(_))) => Key::ToPlant,
        (FieldState::Marked, _) => Key::ToPlough,
        (FieldState::Cut, _) => Key::CutToPlough,
        (FieldState::Frozen, _) => Key::FrozenToPlough,
        (FieldState::Ploughed, _) if task.is_none() => Key::WaitsForWarmth,
        (FieldState::Ploughed, _) => Key::ToSow,
        (FieldState::Sown, Some(Plant::Orchard(_))) if task.is_some() => Key::ToPick,
        (FieldState::Sown, Some(Plant::Orchard(_))) if field.age_days < FARMING.orchard_first_days => Key::YoungTrees,
        (FieldState::Sown, Some(Plant::Orchard(_))) => Key::GrownTrees,
        (FieldState::Sown, _) => match shared::farming::stage(field.growth) {
            Stage::Ploughed | Stage::Sown => Key::StageSown,
            Stage::Sprout => Key::StageSprout,
            Stage::Green => Key::StageGreen,
            Stage::Flower => Key::StageFlower,
            Stage::Ripe => Key::StageRipe,
        },
    };
    // Rounded up, in the days of the clock.
    let after = |days: f64| clock::duration((days * 86_400.0).min(i32::MAX.into()) as i32);
    let left = match plant {
        None => Some((1.0 - field.growth) * FARMING.growth_days / climate.speed).filter(|days| *days > 0.0),
        Some(plant @ Plant::Crop(_)) if field.state == FieldState::Sown && field.growth < 1.0 => {
            days_from(field.growth, plant, &climate)
        }
        Some(Plant::Orchard(_)) if field.state == FieldState::Sown => {
            Some((FARMING.orchard_first_days - field.age_days) / climate.speed).filter(|days| *days > 0.0)
        }
        _ => None,
    };
    let fence = fence(facts, cell)?;
    let level = farming_level(facts).unwrap_or(USUAL_LEVEL);
    let harvest = plant.map(|plant| match plant {
        Plant::Crop(crop) => {
            let kilos = Key::Kilos.with(thousands(field.expected(&crop.params, level)));
            let causes = harvest_causes(field.fertility, level, field.care_at_harvest(), field.waiting_days, field.eaten);
            let causes = causes.into_iter().filter(|(_, by)| (by - 1.0).abs() >= LEAST_EFFECT).take(CAUSES);
            (kilos, causes.map(|(cause, by)| describe(cause, by, field.fertility, level)).collect())
        }
        Plant::Orchard(orchard) => {
            let age = field.age_days.max(FARMING.orchard_first_days);
            let kilos = picking(&orchard.params, orchard.params.months[0], age, level, climate.bloom_froze());
            let eaten = (field.eaten >= LEAST_EFFECT).then(|| describe(HarvestCause::Beasts, 1.0 - field.eaten, 0.0, 0.0));
            (Key::Kilos.with(thousands(field.left(kilos))), Vec::from_iter(eaten))
        }
    });
    let months = |orchard: &Orchard| {
        orchard.params.months.iter().map(|month| text::month(*month)).collect::<Vec<_>>().join(", ")
    };
    let is_crop = !matches!(plant, Some(Plant::Orchard(_)));
    let suits = |crop: &&Crop| suits_climate(Plant::Crop(crop), climate.mean).is_ok();
    Some(FieldSheet {
        stage: stage.into(),
        grown: match (field.state, plant) {
            (_, None) | (FieldState::Sown, Some(Plant::Crop(_))) => Some((field.growth * 100.0) as u32),
            _ => None,
        },
        left: left.map(after),
        soil: field.fertility.round() as i32,
        harvest,
        months: match plant {
            Some(Plant::Orchard(orchard)) => Some(months(orchard)),
            _ => None,
        },
        rotation: is_crop.then(|| field.rotation.iter().map(|id| name(facts, *id)).collect()),
        fence,
        now: field.crop.map_or(Key::RestItself.into(), |id| facts.plant_name(id)),
        choices: match choosing && is_crop {
            true => [(0, Key::RestItself.into())]
                .into_iter()
                .chain(farming.crops.iter().filter(suits).map(|crop| (crop.id, facts.plant_name(crop.id))))
                .collect(),
            false => vec![],
        },
    })
}

/// "Sol à 52 : −17 %"
fn describe(cause: HarvestCause, by: f64, soil: f64, level: f64) -> String {
    let what = match cause {
        HarvestCause::Soil => Key::BecauseOfSoil.with(soil.round()),
        HarvestCause::Knowledge => Key::BecauseOfFarmer.with(level.round()),
        HarvestCause::Care => Key::BecauseOfCare.into(),
        HarvestCause::Waiting => Key::BecauseOfWaiting.into(),
        HarvestCause::Beasts => Key::BecauseOfBeasts.into(),
    };
    let percent = ((by - 1.0) * 100.0).round();
    let sign = if percent < 0.0 { "−" } else { "+" };
    format!("{what} : {sign}{}\u{a0}%", percent.abs())
}

impl FieldSheet {
    pub(super) fn draw(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(row(10.0)).with_children(|p| {
            p.spawn(theme.bold(self.stage.clone(), 16.0, theme::TEXT));
            spacer(p);
            if let Some(left) = &self.left {
                super::sheet::time_left(p, theme, left);
            }
        });
        if let Some(grown) = self.grown {
            gauge(p, grown as f32 / 100.0, theme::GOOD);
        }
        fact(p, theme, Some("relief"), Key::Soil, Key::OutOfHundred.with(self.soil));
        if let Some(months) = &self.months {
            fact(p, theme, Some("soleil"), Key::PickingMonths, months.clone());
        }
        if let Some((kilos, causes)) = &self.harvest {
            let word = if self.months.is_some() { Key::PerPickingWeek } else { Key::ExpectedHarvest };
            fact(p, theme, Some("epi"), word, kilos.clone());
            for cause in causes {
                p.spawn(theme.text(cause.clone(), theme::MUTED));
            }
        }
        match &self.fence {
            Fence::Stands => fact(p, theme, Some("planches"), Key::FenceStands, Key::NoDeerNorBoar),
            Fence::Possible { cost, why } => {
                let mut offer = super::sheet::slot(p, theme, None, |p| {
                    p.spawn(theme.icon("planches", 22.0, theme::TEXT));
                    p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(-1.0) }).with_children(|p| {
                        p.spawn(theme.bold(Key::FenceField, 15.0, theme::TEXT));
                        p.spawn(theme.text(why.clone(), theme::MUTED));
                    });
                    price(p, theme, cost);
                });
                offer.insert((Button, Hover(theme::WELL, theme::LINE), Order::Protect(Protection::FenceField)));
            }
        }
        if let Some(rotation) = &self.rotation {
            let next = rotation.first().unwrap_or(&self.now).clone();
            fact(p, theme, Some("autour"), Key::NextCrop, next);
            p.spawn(row(0.0)).with_children(|p| {
                let word = Key::Rotation.fr();
                button(p, theme, ButtonLook::Quiet, Some("autour"), word, 1.0).insert(Go::Page(Page::Rotation));
            });
        }
    }

    /// What the field grows after this crop. Each touch goes to the server at once.
    pub(super) fn choose(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let Some(rotation) = &self.rotation else { return };
        p.spawn(row(8.0)).with_children(|p| {
            button(p, theme, ButtonLook::Quiet, Some("retour"), "", 0.0)
                .insert((Go::Page(Page::Overview), Tooltip(Key::Back.into())));
            p.spawn(theme.title(Key::Rotation, 23.0));
        });
        p.spawn(theme.text(Key::NowGrows.with(&self.now), theme::TEXT));
        for (i, one) in rotation.iter().enumerate() {
            line(p, false, 32.0).insert(Order::Unrotate(i)).with_children(|p| {
                p.spawn(theme.bold(format!("{}.", i + 1), 14.0, theme::ACCENT));
                p.spawn(theme.bold(one.clone(), 15.0, theme::TEXT));
                spacer(p);
                p.spawn(theme.icon("fermer", 14.0, theme::MUTED));
            });
        }
        note(p, theme, if rotation.is_empty() { Key::SameAgain } else { Key::ThenAgain });
        rule(p);
        p.spawn(theme.text(Key::AddToRotation, theme::MUTED));
        super::sheet::list(p, "rotation", 260, |p| {
            for (id, name) in &self.choices {
                line(p, false, 32.0).insert(Order::Rotate(*id)).with_children(|p| {
                    p.spawn(theme.icon("plus", 14.0, theme::MUTED));
                    p.spawn(theme.bold(name.clone(), 15.0, theme::TEXT));
                });
            }
        });
    }
}
