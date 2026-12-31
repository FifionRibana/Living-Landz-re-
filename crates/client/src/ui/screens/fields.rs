//! Painting fields: what to grow, where it can be, what it would give.

use std::collections::{BTreeMap, HashSet};

use bevy::prelude::*;
use shared::farming::*;
use shared::grid::{GridCell, GridConfig};
use shared::{BuildingTypeEnum, ProfessionEnum};

use super::facts::{Facts, now};
use super::frame::*;
use super::orders::Order;
use super::{Go, Group, Kit, Nav, clock};
use crate::grid::resources::{FieldBrush, Tool, Verdict, Verdicts};
use crate::grid::systems::{plant_color, verdict_color};
use crate::states::{GameView, Overlay};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

/// In `Group::Plant`: 0 while choosing, the number of a plant, or this to clear fields.
const GRASS: usize = 1000;
/// The level the hours of `cultures.json` are given for, while nobody's is known.
pub const USUAL_LEVEL: f64 = 7.0;

/// The tab of the fields, as it is shown.
#[derive(Resource, Default, Clone, PartialEq)]
pub struct Fields {
    /// 1 for the orchards.
    pub kind: usize,
    pub plants: Vec<Line>,
    pub painting: Option<Painting>,
}

#[derive(Clone, PartialEq)]
pub struct Line {
    pub id: i16,
    pub name: String,
    pub color: Color,
}

#[derive(Clone, PartialEq)]
pub struct Painting {
    /// Nothing when fields go back to the grass.
    pub plant: Option<String>,
    /// How many cells of each colour, and why some are refused.
    pub counts: Vec<(Verdict, usize)>,
    /// Why the cell under the cursor is refused.
    pub under: Option<Refusal>,
    pub promise: Option<Promise>,
}

/// What the fields painted would give, in words.
#[derive(Clone, PartialEq)]
pub struct Promise {
    pub kilos: String,
    pub hours: String,
    /// When: the first harvest of a crop, or the months of an orchard.
    pub when: String,
    pub orchard: bool,
    pub level: i32,
}

/// What the brush does, what its cells are worth and what to say of them.
pub(super) fn follow(
    facts: Facts,
    nav: Res<Nav>,
    view: Res<State<GameView>>,
    overlay: Res<State<Overlay>>,
    grid: Res<GridConfig>,
    mut brush: ResMut<FieldBrush>,
    mut verdicts: ResMut<Verdicts>,
    mut shown: ResMut<Fields>,
) {
    let open = *view.get() == GameView::Map && *overlay.get() == Overlay::Works && nav.paints_fields();
    let tool = match nav.at(Group::Plant) {
        _ if !open => None,
        0 => None,
        GRASS => Some(Tool::Grass),
        id => Some(Tool::Plant(id as i16)),
    };
    if brush.tool != tool {
        brush.tool = tool;
    }
    if tool.is_none() && !brush.cells.is_empty() {
        brush.cells.clear();
    }
    if !open {
        verdicts.set_if_neq(default());
        return;
    }
    if !(brush.is_changed() || nav.is_changed() || facts.changed()) {
        return;
    }

    let farming = &facts.game.farming;
    let plant = match tool {
        Some(Tool::Plant(id)) => farming.plant(id),
        _ => None,
    };
    let (found, promise) = match (tool, plant) {
        (Some(Tool::Grass), _) => {
            let fields = brush.cells.iter().filter(|cell| facts.world.field(cell).is_some());
            (fields.map(|cell| (*cell, Verdict::Grass)).collect(), None)
        }
        (Some(Tool::Plant(id)), Some(plant)) => judge(&facts, &grid, &brush.cells, id, plant),
        _ => (vec![], None),
    };
    let under = found.iter().find(|(cell, _)| Some(*cell) == brush.under);
    let under = under.and_then(|(_, verdict)| match verdict {
        Verdict::Refused(why) => Some(*why),
        _ => None,
    });
    let kind = nav.at(Group::PlantKind);
    let name = |id: i16| facts.plant_name(id);
    let line = |plant: Plant, id: i16| Line { id, name: name(id), color: plant_color(plant) };
    shown.set_if_neq(Fields {
        kind,
        plants: match kind {
            0 => farming.crops.iter().map(|crop| line(Plant::Crop(crop), crop.id)).collect(),
            _ => farming.orchards.iter().map(|one| line(Plant::Orchard(one), one.id)).collect(),
        },
        painting: tool.map(|tool| Painting {
            plant: match tool {
                Tool::Plant(id) => Some(name(id)),
                Tool::Grass => None,
            },
            counts: count(&found),
            under,
            promise,
        }),
    });
    verdicts.set_if_neq(Verdicts(found));
}

pub fn climate_at(facts: &Facts, grid: &GridConfig, cell: &GridCell) -> Climate {
    let mean = facts.world.mean(&cell.to_chunk_id(&grid.layout)).unwrap_or_default();
    Climate::now(mean, facts.game.speed_factor.max(1) as f64)
}

fn judge(
    facts: &Facts,
    grid: &GridConfig,
    painted: &[GridCell],
    id: i16,
    plant: Plant,
) -> (Vec<(GridCell, Verdict)>, Option<Promise>) {
    let world = &facts.world;
    // Painted again with the same plant, a field stays as it is.
    let same = |cell: &GridCell| world.field(cell).is_some_and(|field| field.crop == Some(id));
    let cells: Vec<_> = painted.iter().copied().filter(|cell| !same(cell)).collect();
    if cells.is_empty() {
        return (vec![], None);
    }
    let farms = world.loaded_buildings().filter(|one| one.in_use() == Some(BuildingTypeEnum::Ferme));
    let farms: Vec<_> = farms.map(|farm| farm.base_data.cell).collect();
    let crossed: HashSet<_> = world.streets().flat_map(|street| street.cells).collect();
    let land = |cell: &GridCell| {
        let data = world.get_cell(cell)?;
        Some(Land {
            biome: data.biome,
            mean: world.mean(&cell.to_chunk_id(&grid.layout))?,
            built: world.get_building(cell).is_some(),
            field: world.field(cell).is_some(),
            street: crossed.contains(cell),
        })
    };
    let found = survey(&cells, plant, &farms, land);

    let plots = cells.iter().zip(&found).filter_map(|(cell, found)| {
        let soil = world.soil(cell).or_else(|| starting_fertility(land(cell)?.biome))?;
        Some((cell, (soil, (*found).ok()?)))
    });
    let (kept, plots): (Vec<_>, Vec<_>) = plots.unzip();
    let level = farming_level(facts).unwrap_or(USUAL_LEVEL);
    let promise = kept.first().map(|cell| {
        let told = forecast(plant, &plots, level, &climate_at(facts, grid, cell));
        promise(plant, &told, level)
    });
    let verdict = |found: &Result<u32, Refusal>| match *found {
        Ok(distance) => Verdict::Field(reach(distance)),
        Err(why) => Verdict::Refused(why),
    };
    (cells.iter().zip(&found).map(|(cell, found)| (*cell, verdict(found))).collect(), promise)
}

fn promise(plant: Plant, told: &Forecast, level: f64) -> Promise {
    let months = |orchard: &Orchard| {
        orchard.params.months.iter().map(|month| text::month(*month)).collect::<Vec<_>>().join(", ")
    };
    Promise {
        kilos: Key::Kilos.with(thousands(told.kilos)),
        hours: Key::HoursAWeek.with(thousands(told.hours.max(1.0))),
        when: match plant {
            Plant::Orchard(orchard) => months(orchard),
            Plant::Crop(_) => told.days.map_or(Key::Unknown.into(), |days| {
                Key::Around.with(clock::date(now() + (days * 86_400.0) as u64))
            }),
        },
        orchard: matches!(plant, Plant::Orchard(_)),
        level: level.round() as i32,
    }
}

/// The best farmer of the domain, once the server has told of its people.
pub fn farming_level(facts: &Facts) -> Option<f64> {
    let skill = facts.game.people.trades.get(&ProfessionEnum::Farmer.to_id())?.main?;
    let known = facts.people().into_iter().filter_map(|person| person.state);
    known.map(|state| f64::from(state.skill(skill).level)).max_by(f64::total_cmp)
}

/// Rounded, in groups of three figures.
pub fn thousands(value: f64) -> String {
    let (whole, mut out) = (value.round() as u64, String::new());
    for (i, figure) in whole.to_string().chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(figure);
    }
    out.chars().rev().collect()
}

pub fn count(found: &[(GridCell, Verdict)]) -> Vec<(Verdict, usize)> {
    // The nearest first, then the reasons.
    let rank = |verdict: &Verdict| match verdict {
        Verdict::Grass => (0, None),
        Verdict::Field(Reach::Near) => (1, None),
        Verdict::Field(Reach::Far) => (2, None),
        Verdict::Field(Reach::Remote) => (3, None),
        Verdict::Refused(why) => (4, Some(*why)),
    };
    let mut counts = BTreeMap::new();
    for (_, verdict) in found {
        counts.entry(rank(verdict)).or_insert((*verdict, 0)).1 += 1;
    }
    counts.into_values().collect()
}

fn word(verdict: Verdict) -> Key {
    match verdict {
        Verdict::Grass => Key::BackToGrass,
        Verdict::Field(Reach::Near) => Key::NearFarm,
        Verdict::Field(Reach::Far) => Key::FarFromFarm,
        Verdict::Field(Reach::Remote) => Key::RemoteFromFarm,
        Verdict::Refused(why) => refusal(why),
    }
}

fn refusal(why: Refusal) -> Key {
    match why {
        Refusal::Built => Key::CellIsBuilt,
        Refusal::Barren => Key::NothingGrows,
        Refusal::TooCold => Key::TooColdForIt,
        Refusal::TooHot => Key::TooHotForIt,
        Refusal::NoFarm => Key::NoFarm,
        Refusal::NoRoad => Key::NoRoad,
        Refusal::TooFar => Key::TooFarFromRoad,
    }
}

impl Fields {
    pub(super) fn draw(&self, p: &mut ChildSpawnerCommands, kit: &Kit) {
        let theme = &kit.theme;
        match &self.painting {
            None => self.choose(p, theme),
            Some(painting) => painting.draw(p, theme),
        }
        rule(p);
        note(p, theme, Key::FarmersSeeToIt);
    }

    fn choose(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        let kinds = [Key::FieldCrops, Key::Orchards].map(Key::fr);
        segmented(p, theme, &kinds, self.kind, |i| Go::Tab(Group::PlantKind, i));
        p.spawn(Node { height: px(330), ..column(0.0) }).with_children(|p| {
            scroll_list(p, format!("plants {}", self.kind)).with_children(|p| {
                for plant in &self.plants {
                    line(p, false, 34.0).insert(Go::Tab(Group::Plant, plant.id as usize)).with_children(|p| {
                        swatch(p, plant.color);
                        p.spawn(theme.bold(plant.name.clone(), 15.0, theme::TEXT));
                    });
                }
            });
        });
        let word = Key::BackToGrass.fr();
        button(p, theme, ButtonLook::Quiet, Some("feuille"), word, 0.0).insert(Go::Tab(Group::Plant, GRASS));
    }
}

impl Painting {
    fn draw(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(row(8.0)).with_children(|p| {
            let title = self.plant.clone().unwrap_or(Key::BackToGrass.into());
            p.spawn(theme.title(title, 23.0));
            spacer(p);
            let word = Key::ChangePlant.fr();
            button(p, theme, ButtonLook::Quiet, None, word, 0.0).insert(Go::Tab(Group::Plant, 0));
        });
        note(p, theme, if self.plant.is_some() { Key::HowToPaint } else { Key::HowToClear });
        for &(verdict, cells) in &self.counts {
            p.spawn(row(10.0)).with_children(|p| {
                swatch(p, verdict_color(verdict));
                p.spawn(theme.text(word(verdict), theme::TEXT));
                spacer(p);
                p.spawn(theme.bold(cells.to_string(), 15.0, theme::TEXT));
            });
        }
        if let Some(why) = self.under {
            let words = Key::UnderCursor.with(refusal(why).fr().to_lowercase());
            p.spawn(theme.text(words, theme::MUTED));
        }
        if let Some(promise) = &self.promise {
            rule(p);
            let (kilos, when, icon) = match promise.orchard {
                true => (Key::PerPickingWeek, Key::PickingMonths, "arbre"),
                false => (Key::ExpectedHarvest, Key::FirstHarvest, "epi"),
            };
            fact(p, theme, Some(icon), kilos, promise.kilos.clone());
            fact(p, theme, Some("duree"), Key::WorkAtMost, promise.hours.clone());
            fact(p, theme, Some("soleil"), when, promise.when.clone());
            if promise.orchard {
                let days = FARMING.orchard_first_days;
                fact(p, theme, Some("pousse"), Key::FirstFruits, Key::AfterDays.with(days));
            }
            p.spawn(theme.text(Key::ForAFarmer.with(promise.level), theme::MUTED));
        }
        if self.counts.is_empty() {
            return;
        }
        p.spawn(row(6.0)).with_children(|p| {
            if self.counts.iter().any(|(verdict, _)| !matches!(verdict, Verdict::Refused(_))) {
                let word = if self.plant.is_some() { Key::LayFields } else { Key::BackToGrass };
                button(p, theme, ButtonLook::Main, None, word.fr(), 1.6).insert(Order::Fields);
            }
            button(p, theme, ButtonLook::Quiet, None, Key::Erase.fr(), 1.0).insert(Go::Erase);
        });
    }
}

fn swatch(p: &mut ChildSpawnerCommands, color: Color) {
    p.spawn((
        Node { width: px(16), height: px(16), flex_shrink: 0.0, border: px(1).all(), ..default() },
        BorderColor::all(theme::LINE),
        BackgroundColor(color),
    ));
}
