//! What an object is worth, where it comes from, what it changes, and when it is lost.

use bevy::prelude::*;
use shared::ItemTypeEnum;
use shared::goods::{WEAR, effect, stars, value};
use shared::people::Need;
use shared::protocol::InventoryItemData;

use super::facts::{Facts, Person};
use super::frame::*;
use super::pages::Subject;
use super::person::link;
use super::{Go, clock};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

/// Goods that rot within so many days are pointed at.
pub const SOON: f32 = 3.0;

/// A pile of goods, or a single object that wears out. All points go from 0 to 100.
#[derive(PartialEq, Clone, Default)]
pub struct Object {
    pub id: u64,
    pub item: i32,
    pub name: String,
    pub quantity: i32,
    pub quality: f32,
    /// Of what wears out.
    pub condition: Option<f32>,
    /// Of what goes bad, and the days before it is rotten.
    pub fresh: Option<(f32, f32)>,
    /// How far it can be repaired, once it was.
    pub best: Option<i32>,
    pub masterwork: bool,
    pub maker: Option<String>,
    pub made_on: Option<String>,
    /// Its materials, and their quality.
    pub made_of: String,
    /// The one who has it.
    pub with: Option<String>,
    /// What its quality and its condition change.
    pub changes: Vec<String>,
}

/// As shown to `wearer`: they know that they have it.
pub fn object(
    facts: &Facts,
    people: &[Person],
    wearer: Option<&Person>,
    pile: &InventoryItemData,
) -> Object {
    let kind = facts.game.items.iter().find(|kind| kind.id == pile.item_id);
    let wears = kind.is_some_and(|kind| kind.wears);
    let made_of = pile.made_of.iter().map(|&(id, quality)| {
        format!("{} {quality:.0}", facts.item(id))
    });
    let holder = pile.worn.and_then(|(id, _)| people.iter().find(|one| one.id == id));
    let holder = holder.filter(|one| !wearer.is_some_and(|wearer| wearer.id == one.id));
    let (quality, condition) = (pile.quality.into(), pile.condition.into());
    let changes = if wears {
        let tool = kind.is_some_and(|kind| kind.item_type_id == ItemTypeEnum::Tool.to_id());
        used(tool, quality, condition)
    } else {
        let mut recipes = facts.game.recipes.iter().flat_map(|recipe| &recipe.ingredients);
        let material = recipes.any(|one| one.item_id == pile.item_id);
        let mut goods = facts.game.people.goods.iter();
        let food = goods.any(|good| good.item == pile.item_id && good.need == Need::Food);
        let stale = pile.days_left.is_some() && f64::from(pile.freshness) < WEAR.freshness.stale_below;
        let points = Key::PointsToWork.with(signed((quality - WEAR.effect.norm) * WEAR.quality.material));
        let halved = || Key::FeedsHalf.into();
        material.then_some(points).into_iter().chain((food && stale).then(halved)).collect()
    };
    Object {
        id: pile.instance_id,
        item: pile.item_id,
        name: facts.item(pile.item_id),
        quantity: pile.quantity,
        quality: pile.quality,
        condition: wears.then_some(pile.condition),
        fresh: pile.days_left.map(|days| (pile.freshness, days)),
        best: (pile.condition_max < 100.0).then_some(pile.condition_max as i32),
        masterwork: pile.masterwork,
        maker: pile.maker.clone(),
        made_on: pile.made_at.map(clock::date),
        made_of: made_of.collect::<Vec<_>>().join(" · "),
        with: holder.map(|one| one.first_name.clone()),
        changes,
    }
}

/// What using it changes, beside an ordinary one in good condition.
pub fn used(tool: bool, quality: f64, condition: f64) -> Vec<String> {
    if condition <= 0.0 {
        return vec![Key::NoMoreUse.into()];
    }
    let felt = value(quality, condition);
    let percent = ((effect(felt) - 1.0) * 100.0).round() as i32;
    let (more, less) = if tool { (Key::Faster, Key::Slower) } else { (Key::MoreUseful, Key::LessUseful) };
    let main = match percent {
        0 => Key::AsOrdinary.into(),
        1.. => more.with(percent),
        _ => less.with(-percent),
    };
    let points = (felt - WEAR.effect.norm) * WEAR.quality.tool;
    let points = tool.then(|| Key::PointsToWork.with(signed(points)));
    std::iter::once(main).chain(points).collect()
}

fn signed(points: f64) -> String {
    match points.round() as i32 {
        n @ 1.. => format!("+{n}"),
        n => text::number(n),
    }
}

impl Object {
    /// Rotten within three days.
    pub fn lost_soon(&self) -> bool {
        self.fresh.is_some_and(|(_, days)| days <= SOON)
    }

    /// Its condition, or its freshness.
    pub fn state(&self) -> Option<f32> {
        self.condition.or(self.fresh.map(|(fresh, _)| fresh))
    }

    /// How long it keeps, when it goes bad.
    pub fn keeps(&self) -> Option<String> {
        self.fresh.map(|(_, days)| match days {
            ..1.0 => Key::UnderOneDay.into(),
            365.0.. => Key::OverOneYear.into(),
            _ => format!("{} j", days as i32),
        })
    }

    fn keeps_color(&self) -> Color {
        if self.lost_soon() { theme::BAD } else { theme::TEXT }
    }

    /// Stars, then hexagons.
    pub fn levels(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        level(p, theme, Scale::Quality, stars(self.quality));
        if let Some(state) = self.state() {
            level(p, theme, Scale::State, stars(state));
        }
    }

    /// In few lines, to choose one.
    pub fn short<'a>(
        &self,
        p: &'a mut ChildSpawnerCommands,
        theme: &Theme,
        open: bool,
    ) -> EntityCommands<'a> {
        let mut drawn = line(p, open, 62.0);
        // As high as its history asks.
        drawn.entry::<Node>().and_modify(|mut node| {
            node.min_height = node.height;
            node.height = auto();
        });
        let maker = self.masterwork.then(|| Key::Masterwork.into());
        let maker = maker.into_iter().chain(self.maker.as_ref().map(|name| Key::MadeBy.with(name)));
        let words = [
            self.changes.first().cloned().unwrap_or_default(),
            maker.collect::<Vec<String>>().join(" "),
            self.made_of.clone(),
            self.best.map(|best| Key::RepairedUpTo.with(best)).unwrap_or_default(),
        ];
        drawn.with_children(|p| {
            p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..column(0.0) }).with_children(|p| {
                p.spawn(theme.bold(self.name.clone(), 15.0, theme::TEXT));
                for words in words.into_iter().filter(|words| !words.is_empty()) {
                    p.spawn(theme.text(words, theme::MUTED));
                }
                if let Some(name) = &self.with {
                    p.spawn(theme.text(Key::WithSomeone.with(name), theme::TEXT));
                }
            });
            p.spawn(column(2.0)).with_children(|p| self.levels(p, theme));
        });
        drawn
    }

    /// In a square of the reserves, that opens its sheet.
    pub fn tile(&self, p: &mut ChildSpawnerCommands, theme: &Theme, open: bool, go: Go) {
        let rest = if open { theme::LINE } else { Color::NONE };
        p.spawn((
            Button,
            go,
            Hover(rest, theme::LINE),
            BackgroundColor(rest),
            Node { width: px(150), padding: px(4).all(), ..column(3.0) },
        ))
        .with_children(|p| {
            let node = Node {
                height: px(40),
                padding: px(8).horizontal(),
                overflow: Overflow::clip(),
                ..row(6.0)
            };
            well(p, node).with_children(|p| {
                p.spawn(theme.bold(self.name.clone(), 14.0, theme::TEXT));
                spacer(p);
                if self.quantity > 1 {
                    tag(p, theme, text::number(self.quantity));
                }
            });
            self.levels(p, theme);
            if self.lost_soon() {
                p.spawn(theme.text(self.lost(), theme::BAD));
            }
        });
    }

    fn lost(&self) -> String {
        Key::LostIn.with(self.keeps().unwrap_or_default())
    }

    /// Everything about it.
    pub fn sheet(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        p.spawn(row(8.0)).with_children(|p| {
            link(p, theme.title(self.name.clone(), 23.0), Go::Read(Subject::Item(self.item)));
            spacer(p);
            if self.quantity > 1 {
                tag(p, theme, text::number(self.quantity));
            }
        });
        if self.masterwork {
            p.spawn(theme.bold(Key::Masterwork, 15.0, theme::ACCENT));
        }
        let state = if self.condition.is_some() { Key::State } else { Key::Freshness };
        for (scale, name, points) in [
            (Scale::Quality, Key::Quality, Some(self.quality)),
            (Scale::State, state, self.state()),
        ] {
            let Some(points) = points else { continue };
            p.spawn(Node { min_height: px(28), ..row(8.0) }).with_children(|p| {
                p.spawn(theme.text(name, theme::MUTED));
                spacer(p);
                level(p, theme, scale, stars(points));
                p.spawn(Node { width: px(76), justify_content: JustifyContent::End, ..row(0.0) })
                    .with_child(theme.text(Key::OutOf100.with(points as i32), theme::TEXT));
            });
        }
        if let Some(best) = self.best {
            p.spawn(theme.text(Key::RepairedUpTo.with(best), theme::MUTED));
        }
        if self.fresh.is_some() {
            p.spawn(theme.bold(self.lost(), 15.0, self.keeps_color()));
        }
        let made_of = Some(self.made_of.clone()).filter(|words| !words.is_empty());
        for (icon, name, value) in [
            ("stock", Key::Matter, &made_of),
            ("pers", Key::Maker, &self.maker),
            ("sablier", Key::MadeOn, &self.made_on),
            ("gens", Key::WornBy, &self.with),
        ] {
            if let Some(value) = value {
                fact(p, theme, Some(icon), name, value.clone());
            }
        }
        if !self.changes.is_empty() {
            rule(p);
            p.spawn(theme.text(Key::WhatItChanges, theme::MUTED));
            for words in &self.changes {
                p.spawn(theme.bold(words.clone(), 15.0, theme::TEXT));
            }
        }
    }

    pub fn keeps_line(&self, p: &mut ChildSpawnerCommands, theme: &Theme) {
        match self.keeps() {
            Some(words) => p.spawn(theme.text(words, self.keeps_color())),
            None => p.spawn(theme.text(Key::KeepsWell, theme::MUTED)),
        };
    }
}

/// What rots within three days, all piles of a good together.
pub fn lost_soon<'a>(piles: impl IntoIterator<Item = &'a Object>) -> Option<String> {
    let mut lost = std::collections::BTreeMap::new();
    for pile in piles.into_iter().filter(|pile| pile.lost_soon()) {
        *lost.entry(&pile.name).or_insert(0) += pile.quantity;
    }
    let words = lost.into_iter().map(|(name, n)| format!("{name} {}", text::number(n)));
    let words: Vec<_> = words.collect();
    (!words.is_empty()).then(|| words.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_says_what_it_changes() {
        assert_eq!(used(true, 70.0, 100.0), ["8 % plus rapide", "+2 points à la qualité du travail"]);
        assert_eq!(used(true, 50.0, 60.0)[0], "Comme un objet ordinaire");
        // Worn out by half of what it can bear: it is felt as 37.5.
        assert_eq!(used(true, 50.0, 25.0)[0], "4 % plus lent");
        assert_eq!(used(false, 100.0, 80.0), ["20 % plus efficace"]);
        assert_eq!(used(true, 90.0, 0.0), ["Hors d'usage : il ne sert plus"]);
    }

    #[test]
    fn what_is_lost_soon_is_told_once_for_each_good() {
        let pile = |name: &str, quantity, days| Object {
            name: name.into(),
            quantity,
            fresh: Some((40.0, days)),
            ..default()
        };
        let piles = [pile("Viande", 5, 2.9), pile("Lait", 4, 0.5), pile("Viande", 3, 1.0), pile("Pain", 9, 3.1)];
        assert_eq!(lost_soon(&piles).as_deref(), Some("Lait 4, Viande 8"));
        assert_eq!(lost_soon(&piles[3..]), None);
        assert_eq!((piles[1].keeps(), piles[3].keeps()), (Some("moins d'un jour".into()), Some("3 j".into())));
    }
}
