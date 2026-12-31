//! The family of someone: parents, brothers and sisters, partner and children, the dead too.

use bevy::prelude::*;
use shared::people::{Stats, Trait, settings};
use shared::protocol::people::Kin;

use super::facts::Facts;
use super::pages::STATS;
use super::{Go, Kit, at};
use crate::ui::text::{self, Key};
use crate::ui::theme::{self, Theme};
use crate::ui::widgets::*;

const FACE: Vec2 = Vec2::new(66.0, 76.0);
/// From the middle of someone to the middle of the next.
const STEP: f32 = 104.0;
/// A couple whose two families are shown needs more.
const WIDE_STEP: f32 = 2.0 * STEP;
const ROW: f32 = 172.0;
const LINE: f32 = 3.0;
/// Those who fit beside or under someone.
const MOST_SIBLINGS: usize = 2;
const MOST_CHILDREN: usize = 5;

#[derive(PartialEq, Clone)]
pub struct Member {
    pub id: u64,
    pub first_name: String,
    pub name: String,
    pub face: Handle<Image>,
    pub age: i32,
    pub child: bool,
    pub dead: bool,
    /// The trade of someone who lives here.
    pub job: Option<String>,
}

/// The one chosen and their family.
#[derive(PartialEq, Clone)]
pub struct Tree {
    pub one: Member,
    pub parents: Vec<Member>,
    pub siblings: Vec<Member>,
    pub partner: Option<Member>,
    pub partners_parents: Vec<Member>,
    pub children: Vec<Member>,
    /// At birth, then those of the parents when both are known.
    pub stats: Stats,
    pub between: Option<(Stats, Stats)>,
    /// The name of each trait, and who it comes from.
    pub traits: Vec<(String, Option<String>)>,
}

pub fn tree(facts: &Facts, id: u64) -> Option<Tree> {
    let families = &facts.outlook.families;
    let game = &facts.game;
    let trait_name = |one: Trait| {
        let id = game.people.trait_rule(one).map(|rule| rule.id);
        id.and_then(|id| game.name("trait", id.into(), super::facts::FRENCH))
            .unwrap_or_default()
    };
    grow(families, id, trait_name, |kin| {
        let person = facts.person(kin.id);
        let face = match &person {
            Some(person) => person.face.clone(),
            None => facts.portrait(kin.avatar_url.as_deref()),
        };
        (face, person.map(|person| person.job_name().to_owned()))
    })
}

/// `look` gives the face and the trade.
pub fn grow(
    families: &[Kin],
    id: u64,
    trait_name: impl Fn(Trait) -> String,
    look: impl Fn(&Kin) -> (Handle<Image>, Option<String>),
) -> Option<Tree> {
    let find = |id: Option<u64>| families.iter().find(|kin| Some(kin.id) == id);
    let member = |kin: &Kin| {
        let (face, job) = look(kin);
        Member {
            id: kin.id,
            first_name: kin.first_name.clone(),
            name: format!("{} {}", kin.first_name, kin.last_name)
                .trim()
                .into(),
            face,
            age: kin.age as i32,
            child: kin.age < settings::ADULT_AGE,
            dead: kin.dead,
            job,
        }
    };
    let parents = |kin: &Kin| -> Vec<Member> {
        [kin.father, kin.mother]
            .into_iter()
            .filter_map(find)
            .map(member)
            .collect()
    };
    let one = find(Some(id))?;
    let shares = |other: &&Kin| {
        other.id != one.id
            && (one.father.is_some() && other.father == one.father
                || one.mother.is_some() && other.mother == one.mother)
    };
    let of_theirs = |other: &&Kin| [other.father, other.mother].contains(&Some(one.id));
    let partner = find(one.partner);
    Some(Tree {
        parents: parents(one),
        siblings: families
            .iter()
            .filter(shares)
            .take(MOST_SIBLINGS)
            .map(member)
            .collect(),
        partner: partner.map(member),
        partners_parents: partner.map(parents).unwrap_or_default(),
        children: families
            .iter()
            .filter(of_theirs)
            .take(MOST_CHILDREN)
            .map(member)
            .collect(),
        stats: one.stats,
        between: find(one.father)
            .zip(find(one.mother))
            .map(|(a, b)| (a.stats, b.stats)),
        traits: one
            .traits
            .iter()
            .map(|(kind, from)| {
                (
                    trait_name(*kind),
                    find(*from).map(|kin| kin.first_name.clone()),
                )
            })
            .collect(),
        one: member(one),
    })
}

/// Where everyone stands: the middle of their face, from the left of the tree.
struct Places<'a> {
    rows: [Vec<(f32, &'a Member)>; 3],
    /// Middle of a couple, its row, and where its children stand.
    unions: Vec<(f32, usize, Vec<f32>)>,
    width: f32,
}

impl Tree {
    fn places(&self) -> Places<'_> {
        let around = |middle: f32, count: usize, i: usize| {
            middle + (i as f32 - (count as f32 - 1.0) / 2.0) * STEP
        };
        let mut row: Vec<(f32, &Member)> = self
            .siblings
            .iter()
            .enumerate()
            .map(|(i, one)| (i as f32 * STEP, one))
            .collect();
        let here = row.len() as f32 * STEP;
        row.push((here, &self.one));
        let brood: Vec<f32> = row.iter().map(|one| one.0).collect();
        let step = if self.partners_parents.is_empty() {
            STEP
        } else {
            WIDE_STEP
        };
        let partner = self.partner.as_ref().map(|one| (here + step, one));

        let (mut above, mut unions) = (vec![], vec![]);
        let mut couple = |middle: f32, parents: &'_ [Member], under: Vec<f32>| -> Vec<f32> {
            if !parents.is_empty() {
                unions.push((middle, 0, under));
            }
            (0..parents.len())
                .map(|i| around(middle, parents.len(), i))
                .collect()
        };
        let spots = couple(here / 2.0, &self.parents, brood);
        above.extend(spots.into_iter().zip(&self.parents));
        if let Some((x, _)) = partner {
            let spots = couple(x, &self.partners_parents, vec![x]);
            above.extend(spots.into_iter().zip(&self.partners_parents));
        }
        let middle = partner.map_or(here, |(x, _)| (here + x) / 2.0);
        let count = self.children.len();
        let children: Vec<(f32, &Member)> = self
            .children
            .iter()
            .enumerate()
            .map(|(i, one)| (around(middle, count, i), one))
            .collect();
        if count > 0 || partner.is_some() {
            unions.push((middle, 1, children.iter().map(|one| one.0).collect()));
        }
        row.extend(partner);

        let mut rows = [above, row, children];
        let every = || rows.iter().flatten().map(|one| one.0);
        let left = every().fold(f32::MAX, f32::min) - STEP / 2.0;
        let width = every().fold(f32::MIN, f32::max) + STEP / 2.0 - left;
        rows.iter_mut().flatten().for_each(|one| one.0 -= left);
        for (middle, _, under) in &mut unions {
            *middle -= left;
            under.iter_mut().for_each(|x| *x -= left);
        }
        Places {
            rows,
            unions,
            width,
        }
    }

    pub fn draw(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        let places = self.places();
        let size = Node {
            width: px(places.width),
            height: px(2.0 * ROW + 130.0),
            flex_shrink: 0.0,
            ..default()
        };
        p.spawn(size).with_children(|p| {
            let mut line = |x: f32, y: f32, width: f32, height: f32| {
                let node = Node {
                    width: px(width),
                    height: px(height),
                    ..default()
                };
                p.spawn((
                    at(x - LINE / 2.0, y - LINE / 2.0, node),
                    BackgroundColor(theme::MUTED),
                ));
            };
            for (middle, row, under) in &places.unions {
                let y = *row as f32 * ROW + FACE.y / 2.0;
                let of_couple = || {
                    let near = places.rows[*row].iter().map(|one| one.0);
                    near.filter(|x| (x - middle).abs() <= WIDE_STEP / 2.0 + 1.0)
                };
                let (from, to) = (
                    of_couple().fold(*middle, f32::min),
                    of_couple().fold(*middle, f32::max),
                );
                // A sibling is not part of the couple.
                let from = if *row == 1 {
                    middle - (to - middle)
                } else {
                    from
                };
                line(from, y, to - from + LINE, LINE);
                if under.is_empty() {
                    continue;
                }
                let bus = y + ROW - FACE.y / 2.0 - 16.0;
                // Under the words of someone alone.
                let alone = places.rows[*row]
                    .iter()
                    .any(|one| (one.0 - middle).abs() < 1.0);
                let top = if alone { y + 72.0 } else { y };
                line(*middle, top, LINE, bus - top);
                let left = under.iter().copied().fold(*middle, f32::min);
                let right = under.iter().copied().fold(*middle, f32::max);
                line(left, bus, right - left + LINE, LINE);
                for x in under {
                    line(*x, bus, LINE, 20.0);
                }
            }
            for (row, members) in places.rows.iter().enumerate() {
                for (x, one) in members {
                    let node = Node {
                        width: px(STEP),
                        align_items: AlignItems::Center,
                        ..column(0.0)
                    };
                    p.spawn((
                        at(x - STEP / 2.0, row as f32 * ROW, node),
                        Interaction::default(),
                        Tooltip(one.name.clone()),
                        Go::Kin(one.id),
                    ))
                    .with_children(|p| face(p, kit, theme, one, one.id == self.one.id));
                }
            }
        });
    }

    /// Who they are, and what they owe to their parents.
    pub fn detail(&self, p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme) {
        p.spawn(row(12.0)).with_children(|p| {
            portrait(p, kit, theme, &self.one, false);
            let under = match (&self.one.job, self.one.dead, self.one.child) {
                (_, true, _) => Key::DiedAt.with(self.one.age),
                (Some(job), ..) => format!("{job}, {}", Key::YearsOld.with(self.one.age)),
                (None, _, true) => {
                    format!("{}, {}", Key::AChild.fr(), Key::YearsOld.with(self.one.age))
                }
                _ => Key::YearsOld.with(self.one.age),
            };
            p.spawn((
                column(-2.0),
                children![
                    theme.title(self.one.name.clone(), theme::TITLE),
                    theme.text(under, theme::MUTED)
                ],
            ));
        });
        for stat in STATS {
            let (icon, name) = text::stat(stat);
            let value = self.stats.get(stat);
            p.spawn(row(10.0)).with_children(|p| {
                p.spawn(theme.icon(icon, 19.0, theme::TEXT));
                p.spawn(Node {
                    width: px(88),
                    ..default()
                })
                .with_child(theme.text(name, theme::TEXT));
                p.spawn(Node {
                    flex_grow: 1.0,
                    height: px(18),
                    justify_content: JustifyContent::Center,
                    ..column(0.0)
                })
                .with_children(|p| {
                    // The band goes from one parent to the other.
                    if let Some((a, b)) = self.between.map(|(a, b)| (a.get(stat), b.get(stat))) {
                        let share = |value: i32| value as f32 / 18.0 * 100.0;
                        p.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: percent(share(a.min(b))),
                                width: percent(share((a - b).abs()).max(2.0)),
                                height: px(18),
                                ..default()
                            },
                            BackgroundColor(theme::LINE_STRONG),
                        ));
                    }
                    gauge(p, value as f32 / 18.0, theme::GOOD);
                });
                p.spawn(theme.bold(value.to_string(), 16.0, theme::TEXT));
            });
        }
        p.spawn(theme.text(
            if self.between.is_some() {
                Key::FromOneParent
            } else {
                Key::AtTheirBirth
            },
            theme::MUTED,
        ));
        if !self.traits.is_empty() {
            p.spawn(theme.bold(Key::Traits, 15.0, theme::TEXT));
        }
        for (name, from) in &self.traits {
            p.spawn(row(8.0)).with_children(|p| {
                p.spawn(theme.bold(name.clone(), 15.0, theme::TEXT));
                if let Some(from) = from {
                    p.spawn(theme.text(Key::From_.with(from), theme::MUTED));
                }
            });
        }
    }
}

fn portrait(
    p: &mut ChildSpawnerCommands,
    kit: &mut Kit,
    theme: &Theme,
    one: &Member,
    chosen: bool,
) {
    let look = Token {
        // Nobody drew the children yet.
        image: (!one.child).then(|| one.face.clone()),
        frame: chosen.then_some((theme::TEXT, 1.0)),
        health: if one.dead { 0.0 } else { 1.0 },
        ..default()
    };
    token(p, &mut kit.tokens, look, FACE).with_children(|p| {
        if one.child {
            p.spawn(theme.icon("pers", 30.0, theme::TEXT));
        }
    });
}

fn face(p: &mut ChildSpawnerCommands, kit: &mut Kit, theme: &Theme, one: &Member, chosen: bool) {
    portrait(p, kit, theme, one, chosen);
    p.spawn((
        Node {
            padding: px(5).horizontal(),
            margin: UiRect::top(px(-8)),
            ..default()
        },
        BackgroundColor(theme::WELL),
        children![theme.bold(one.first_name.clone(), 14.0, theme::TEXT)],
    ));
    let age = if one.dead { Key::DiedAt } else { Key::YearsOld };
    p.spawn(theme.text(age.with(one.age), theme::MUTED));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kin(id: u64, father: Option<u64>, mother: Option<u64>, partner: Option<u64>) -> Kin {
        Kin {
            id,
            first_name: id.to_string(),
            last_name: String::new(),
            avatar_url: None,
            age: 30.0,
            dead: false,
            father,
            mother,
            partner,
            stats: Stats::all(11),
            traits: vec![],
        }
    }

    #[test]
    fn nobody_stands_on_someone_else() {
        let mut families = vec![
            kin(1, None, None, Some(2)),
            kin(2, None, None, Some(1)),
            kin(3, None, None, None),
            kin(4, None, None, Some(3)),
            kin(5, Some(1), Some(2), Some(6)),
            kin(6, Some(3), Some(4), Some(5)),
        ];
        families.extend((7..9).map(|id| kin(id, Some(1), Some(2), None)));
        families.extend((10..15).map(|id| kin(id, Some(5), Some(6), None)));
        for one in &families {
            let tree = grow(&families, one.id, |_| String::new(), |_| default()).unwrap();
            let places = tree.places();
            for row in &places.rows {
                for pair in row.windows(2) {
                    assert!(pair[1].0 - pair[0].0 >= STEP - 0.1, "around {}", one.id);
                }
            }
            assert!(places.width <= 640.0, "{} around {}", places.width, one.id);
        }
        let tree = grow(&families, 5, |_| String::new(), |_| default()).unwrap();
        assert_eq!(
            (tree.parents.len(), tree.siblings.len(), tree.children.len()),
            (2, 2, 5)
        );
        assert_eq!(
            (tree.partner.unwrap().id, tree.partners_parents.len()),
            (6, 2)
        );
    }
}
