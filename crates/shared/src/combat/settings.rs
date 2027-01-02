use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::people::Stats;

const FILE: &str = include_str!("../../../../tools/game_seed/data/combat.json");

/// Every number of a fight, from `combat.json`.
pub static COMBAT: LazyLock<Combat> = LazyLock::new(|| serde_json::from_str(FILE).unwrap());

#[derive(Debug, Deserialize)]
pub struct Combat {
    pub settings: Settings,
    pub actions: Vec<ActionRule>,
    pub reactions: Vec<ReactionRule>,
    pub weapons: Vec<Weapon>,
    pub armors: Vec<Armor>,
    pub shield: Shield,
    pub foes: Vec<Foe>,
    pub postures: Vec<PostureRule>,
    pub wounds: Vec<WoundRule>,
    pub down: Down,
    pub stress: Stress,
    pub groups: Groups,
    pub cover: Vec<Cover>,
    pub walls: Walls,
    /// The sentences of each line, by key. In French, with `{a}`, `{d}`, `{n}` and `{r}`.
    pub log: HashMap<String, Vec<String>>,
}

impl Combat {
    pub fn weapon(&self, slug: &str) -> Option<&Weapon> {
        self.weapons.iter().find(|weapon| weapon.slug == slug)
    }

    /// The weapon that an object of the game is.
    pub fn weapon_of(&self, item: i32) -> Option<&Weapon> {
        self.weapons.iter().find(|weapon| weapon.item_id == Some(item))
    }

    pub fn armor(&self, slug: &str) -> Option<&Armor> {
        self.armors.iter().find(|armor| armor.slug == slug)
    }

    /// The armour that these objects make: each piece is worth its part of the whole.
    pub fn armor_of(&self, worn: &[i32]) -> Armor {
        let pieces = |armor: &Armor| armor.items.iter().filter(|item| worn.contains(item)).count();
        let armor = self.armors.iter().max_by_key(|armor| pieces(armor)).unwrap();
        let part = pieces(armor) as f64 / armor.items.len().max(1) as f64;
        Armor { armor: armor.armor * part, weight: armor.weight * part, ..armor.clone() }
    }

    pub fn cover(&self, slug: &str) -> Option<&Cover> {
        self.cover.iter().find(|cover| cover.slug == slug)
    }

    pub fn foe(&self, slug: &str) -> Option<&Foe> {
        self.foes.iter().find(|foe| foe.slug == slug)
    }
}

#[derive(Debug, Deserialize)]
pub struct Settings {
    pub health: Health,
    pub breath: Breath,
    pub initiative: Initiative,
    pub damage: Damage,
    /// The least and the greatest chance of a reaction.
    pub reaction_cap: [f64; 2],
    pub surrounded: Surrounded,
    pub last_breath: LastBreath,
    /// What the quality of a weapon is worth.
    pub quality: Quality,
    pub ranged: Ranged,
    pub flee: Flee,
    pub modifiers: HashMap<State, StateRule>,
    /// How often each one acts when nobody waits.
    pub continuous_turn_s: f64,
}

#[derive(Debug, Deserialize)]
pub struct Health {
    pub base: i32,
    pub per_vigor: i32,
}

#[derive(Debug, Deserialize)]
pub struct Breath {
    pub base: i32,
    pub per_vigor: i32,
    pub back_per_turn: i32,
}

#[derive(Debug, Deserialize)]
pub struct Initiative {
    pub dexterity: f64,
    /// For each level.
    pub skill: f64,
    pub weight: f64,
    /// For someone about to fall.
    pub wound_max: f64,
    pub spread: f64,
    /// For each level of command, and each point of presence, of the officer of a group.
    pub group_officer: f64,
}

#[derive(Debug, Deserialize)]
pub struct Damage {
    pub per_vigor: f64,
    pub per_dexterity: f64,
    pub per_dexterity_ranged: f64,
    pub per_level: f64,
    pub spread: f64,
    /// A blow that the armour stops finds its gap at times.
    pub gap_chance: f64,
    pub gap_damage: i32,
}

#[derive(Debug, Deserialize)]
pub struct Surrounded {
    pub per_extra_attacker: f64,
    pub max: f64,
}

#[derive(Debug, Deserialize)]
pub struct LastBreath {
    /// Part of the life under which someone reacts better.
    pub below: f64,
    pub reaction: f64,
}

#[derive(Debug, Deserialize)]
pub struct Quality {
    at_0: f64,
    at_50: f64,
    at_100: f64,
}

impl Quality {
    pub fn effect(&self, quality: f64) -> f64 {
        if quality < 50.0 {
            self.at_0 + (self.at_50 - self.at_0) * quality / 50.0
        } else {
            self.at_50 + (self.at_100 - self.at_50) * (quality - 50.0) / 50.0
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Ranged {
    pub base: f64,
    pub per_dexterity: f64,
    pub per_perception: f64,
    pub per_level: f64,
    /// What a shot is worth against someone within reach of a blade.
    pub at_contact: f64,
}

#[derive(Debug, Deserialize)]
pub struct Flee {
    pub base: f64,
    pub per_dexterity: f64,
    pub per_extra_hunter: f64,
    pub cap: [f64; 2],
}

/// What a blow leaves someone in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Exposed,
    OffBalance,
    Momentum,
    Guarding,
}

impl State {
    pub fn rule(self) -> &'static StateRule {
        &COMBAT.settings.modifiers[&self]
    }
}

#[derive(Debug, Deserialize)]
pub struct StateRule {
    pub name_fr: String,
    #[serde(default)]
    pub reaction: f64,
    #[serde(default)]
    pub initiative: f64,
    pub until: Until,
}

/// What ends a state. One that ended too early would be of no use to anyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Until {
    /// The next blow received.
    Blow,
    /// Their next action.
    Action,
    /// Their next place in the order of the turn.
    Order,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Strike,
    Heavy,
    Feint,
    Shoot,
    Guard,
    LastStand,
    Flee,
    Yield,
}

impl Action {
    pub fn rule(self) -> &'static ActionRule {
        COMBAT.actions.iter().find(|rule| rule.slug == self).unwrap()
    }
}

#[derive(Debug, Deserialize)]
pub struct ActionRule {
    pub slug: Action,
    pub name_fr: String,
    /// Times an ordinary blow.
    pub damage: f64,
    /// What it costs; less than zero, it gives some back.
    pub breath: i32,
    pub speed: f64,
    /// Turns to wait before doing it again.
    pub cooldown: u32,
    /// What it changes to any reaction, then to some.
    #[serde(default)]
    pub react: f64,
    #[serde(default)]
    pub react_by: HashMap<Reaction, f64>,
    /// The reactions that leave exposed, whatever happens.
    #[serde(default)]
    pub opens: Vec<Reaction>,
    #[serde(default)]
    pub ranged: bool,
    /// Only under this part of the life.
    pub below: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Reaction {
    Dodge,
    Parry,
    Brace,
    Counter,
}

impl Reaction {
    pub const ALL: [Self; 4] = [Self::Dodge, Self::Parry, Self::Brace, Self::Counter];

    pub fn rule(self) -> &'static ReactionRule {
        COMBAT.reactions.iter().find(|rule| rule.slug == self).unwrap()
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Dodge => "dodge",
            Self::Parry => "parry",
            Self::Brace => "brace",
            Self::Counter => "counter",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ReactionRule {
    pub slug: Reaction,
    pub name_fr: String,
    pub breath: i32,
    #[serde(default)]
    pub base: f64,
    /// For each point above the average: of the one who reacts, then of the attacker.
    #[serde(default)]
    pub own: PerStat,
    #[serde(default)]
    pub foe: PerStat,
    #[serde(default)]
    pub per_level: f64,
    #[serde(default)]
    pub per_weight: f64,
    #[serde(default)]
    pub shield: f64,
    #[serde(default)]
    pub bare: f64,
    #[serde(default)]
    pub success: Outcome,
    #[serde(default)]
    pub fail: Outcome,
    /// To brace never fails: the part taken, and what the armour is worth then.
    #[serde(default)]
    pub taken: f64,
    #[serde(default)]
    pub range: [f64; 2],
    #[serde(default)]
    pub armor_factor: f64,
    pub needs: Option<Needs>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PerStat {
    vigor: f64,
    dexterity: f64,
    will: f64,
}

impl PerStat {
    pub fn of(&self, stats: &Stats) -> f64 {
        self.vigor * above(stats.vigor) + self.dexterity * above(stats.dexterity) + self.will * above(stats.will)
    }
}

/// Points above an ordinary person.
pub(super) fn above(stat: i32) -> f64 {
    f64::from(stat - AVERAGE)
}

#[derive(Debug, Default, Deserialize)]
pub struct Outcome {
    /// The part of the blow.
    pub taken: f64,
    pub gives: Option<State>,
    pub foe_gets: Option<State>,
    /// The part of an ordinary blow given back.
    #[serde(default)]
    pub returns: f64,
}

#[derive(Debug, Deserialize)]
pub struct Needs {
    pub dexterity: i32,
    pub level: f64,
}

#[derive(Debug, Deserialize)]
pub struct Weapon {
    pub slug: String,
    pub name_fr: String,
    /// Nothing where the game has no such object yet.
    pub item_id: Option<i32>,
    pub damage: f64,
    pub weight: f64,
    #[serde(default)]
    pub ranged: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Armor {
    pub slug: String,
    pub name_fr: String,
    pub armor: f64,
    pub weight: f64,
    #[serde(default)]
    pub items: Vec<i32>,
}

#[derive(Debug, Deserialize)]
pub struct Shield {
    pub item_id: i32,
    pub weight: f64,
}

/// A beast or a bandit.
#[derive(Debug, Deserialize)]
pub struct Foe {
    pub slug: String,
    pub name_fr: String,
    /// In the order of [`Stats`].
    pub stats: [i32; 6],
    pub level: f64,
    #[serde(flatten)]
    pub body: Body,
    pub actions: Vec<Action>,
    /// The first one is their habit.
    pub reactions: Vec<Reaction>,
    /// Parts of the life under which they flee, and under which they only think of hitting hard.
    pub flees_below: f64,
    #[serde(default)]
    pub enraged_below: f64,
    /// They flee when there are this many times more people than them.
    pub flees_outnumbered: Option<f64>,
    /// All of them on the same one.
    #[serde(default)]
    pub pack: bool,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Body {
    /// Armed as people are.
    Armed { weapon: String, armor_worn: String },
    Beast { health: i32, damage: f64, armor: f64, weight: f64 },
}

/// What someone does when nobody chooses for them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Posture {
    Aggressive,
    #[default]
    Defensive,
    Cautious,
    Protector,
}

impl Posture {
    pub const ALL: [Self; 4] = [Self::Aggressive, Self::Defensive, Self::Cautious, Self::Protector];

    pub fn rule(self) -> &'static PostureRule {
        COMBAT.postures.iter().find(|rule| rule.slug == self).unwrap()
    }
}

#[derive(Debug, Deserialize)]
pub struct PostureRule {
    pub slug: Posture,
    pub name_fr: String,
    pub rule_fr: String,
    /// Under this much breath, they take some back.
    pub guard_below: i32,
    pub flees_below: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    #[default]
    None,
    Light,
    Medium,
    Severe,
}

impl Severity {
    pub fn rule(self) -> &'static WoundRule {
        COMBAT.wounds.iter().find(|wound| wound.slug == self).unwrap()
    }
}

#[derive(Debug, Deserialize)]
pub struct WoundRule {
    pub slug: Severity,
    pub name_fr: String,
    /// The part of the life lost.
    #[serde(default)]
    pub lost_from: f64,
    pub days: f64,
    /// How fast they work.
    pub work: f64,
}

/// What becomes of those who fall.
#[derive(Debug, Deserialize)]
pub struct Down {
    /// The chance to die, with a healer and without.
    pub dies: f64,
    pub dies_alone: f64,
    pub per_vigor: f64,
    pub beaten_too_hard: f64,
    /// How much faster a healer makes a wound heal.
    pub healer_speed: f64,
    /// The part of the life at which a duel stops.
    pub duel_stops_at: f64,
}

/// Points of stress that a fight leaves.
#[derive(Debug, Deserialize)]
pub struct Stress {
    pub fight: f64,
    pub wounded: f64,
    pub severe: f64,
    pub companion_dead: f64,
    pub lost: f64,
    pub won: f64,
}

impl Stress {
    /// For one of those who come back. `dead`: whether a companion did not.
    pub fn of(&self, won: bool, wound: Severity, dead: bool) -> f64 {
        let wound = match wound {
            Severity::None => 0.0,
            Severity::Severe => self.severe,
            _ => self.wounded,
        };
        self.fight + wound + if dead { self.companion_dead } else { 0.0 } + if won { self.won } else { self.lost }
    }
}

/// The battles of groups.
#[derive(Debug, Deserialize)]
pub struct Groups {
    pub types: Vec<KindRule>,
    pub orders: Vec<GroupOrderRule>,
    pub versus: Vec<Versus>,
    /// How much of the blows lands in a turn.
    pub pace: f64,
    /// No more people than this fight at once.
    pub front: u32,
    /// The part of a blow that the one struck gives back.
    pub return_blow: f64,
    pub max_turns: u32,
    pub morale: Morale,
    pub officer: OfficerRule,
    pub commander: CommanderRule,
    pub losses: Losses,
    /// Not in the reference, where a group holds on one cell.
    pub spread: Spread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupKind {
    Infantry,
    Spears,
    Archers,
    Cavalry,
}

impl GroupKind {
    pub fn rule(self) -> &'static KindRule {
        COMBAT.groups.types.iter().find(|rule| rule.slug == self).unwrap()
    }
}

#[derive(Debug, Deserialize)]
pub struct KindRule {
    pub slug: GroupKind,
    pub name_fr: String,
    /// Cells of meadow in a turn.
    #[serde(rename = "move")]
    pub walk: f64,
    pub reach: u32,
    #[serde(default = "one")]
    pub damage: f64,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupOrder {
    Charge,
    Hold,
    Flank,
    Shoot,
    Withdraw,
}

impl GroupOrder {
    pub const ALL: [Self; 5] = [Self::Charge, Self::Hold, Self::Flank, Self::Shoot, Self::Withdraw];

    pub fn rule(self) -> &'static GroupOrderRule {
        COMBAT.groups.orders.iter().find(|rule| rule.slug == self).unwrap()
    }
}

#[derive(Debug, Deserialize)]
pub struct GroupOrderRule {
    pub slug: GroupOrder,
    pub name_fr: String,
    pub help_fr: String,
    pub damage: f64,
    /// Instead of `damage` when a friend holds the same enemy.
    pub with_ally: Option<f64>,
    /// The part of the blows received.
    pub taken: f64,
    pub speed: f64,
    /// The part of a blow given back, if not the usual one.
    pub returns: Option<f64>,
    #[serde(default)]
    pub breaks_cover: bool,
    #[serde(default)]
    pub morale: f64,
}

/// What a kind of group is worth against another.
#[derive(Debug, Deserialize)]
pub struct Versus {
    pub who: GroupKind,
    pub order: GroupOrder,
    pub against: GroupKind,
    pub target_order: Option<GroupOrder>,
    pub factor: f64,
}

#[derive(Debug, Deserialize)]
pub struct Morale {
    pub base: f64,
    pub per_presence: f64,
    pub per_level: f64,
    /// For the loss of the whole group.
    pub lost_share: f64,
    pub ally_routs: f64,
    pub officer_lost: f64,
    pub commander_lost: f64,
    pub surrounded: f64,
    pub back_per_turn: f64,
    pub rout_below: f64,
    pub rally_from: f64,
    pub max: f64,
}

#[derive(Debug, Deserialize)]
pub struct OfficerRule {
    /// The chance to lose them with the whole group.
    pub lost_per_share: f64,
    pub lost_factor: HashMap<GroupOrder, f64>,
    pub initiative_if_lost: f64,
}

/// A lord who fights beside a group.
#[derive(Debug, Deserialize)]
pub struct CommanderRule {
    pub morale: f64,
    pub initiative: f64,
    pub damage: f64,
    /// The chance to be wounded if the whole group is lost.
    pub wounded_per_share: f64,
}

/// What becomes of the missing: the rest are scattered, and come back.
#[derive(Debug, Deserialize)]
pub struct Losses {
    pub dead: f64,
    pub wounded: f64,
}

#[derive(Debug, Deserialize)]
pub struct Spread {
    pub people_per_cell: u32,
    pub cells_max: usize,
}

/// What a cell is worth for those who hold it.
#[derive(Debug, Deserialize)]
pub struct Cover {
    pub slug: String,
    pub name_fr: String,
    /// The part of the arrows that it stops. Half of that in close combat.
    #[serde(default)]
    pub cover: f64,
    #[serde(default = "one")]
    pub slow: f64,
    #[serde(default)]
    pub blocked: bool,
    #[serde(default)]
    pub hides: bool,
    /// What the first blow of those who were hidden is worth.
    #[serde(default)]
    pub ambush: f64,
    /// Cells more for a shot.
    #[serde(default)]
    pub reach: u32,
    /// So many cells around: what the blows are worth, and the courage given back each turn.
    pub damage_near: Option<(i32, f64)>,
    pub morale_near: Option<(i32, f64)>,
    #[serde(default)]
    pub stops_charge: bool,
}

/// A wall multiplies those who hold it. Nothing in the game has one yet.
#[derive(Debug, Deserialize)]
pub struct Walls {
    pub levels: Vec<f64>,
    pub men_per_cell: f64,
}

// Not in the file: the reference writes them in its formulas.

/// Those against whom turns are offered, however few they are.
pub(super) const DANGEROUS: [&str; 2] = ["bear", "banditChief"];
/// The statistics of an ordinary person.
pub(super) const AVERAGE: i32 = 11;
/// The damage of an ordinary person, against whom a habit is chosen.
pub(super) const ORDINARY_DAMAGE: f64 = 18.0;
/// What a point of breath is worth, in life, when a habit is chosen.
pub(super) const BREATH_WORTH: f64 = 0.3;
/// The part of a blow that is hoped for from a counter-attack.
pub(super) const COUNTER_HOPE: f64 = 0.7;
pub(super) const SHOT_CAP: [f64; 2] = [0.1, 0.95];
/// The least part of a blow given back, and what chance adds to it.
pub(super) const RETURNED: [f64; 2] = [0.8, 0.4];
/// What a unit of weight takes from the speed of someone who flees.
pub(super) const FLEE_WEIGHT: f64 = 0.3;
/// What each step between them gives to someone who flees.
pub(super) const FLEE_GAP: f64 = 0.12;
/// How often someone left to their habits strikes a heavy blow.
pub(super) const HEAVY_HABIT: f64 = 0.3;
/// The turns when someone defensive takes a guard: one in three, the third.
pub(super) const GUARD_TURN: [u32; 2] = [3, 2];
/// Beaten too hard: this much under zero, as a part of the life.
pub(super) const TOO_HARD: f64 = -0.25;
/// Without turns: the part of a turn that separates the first from the last, the seconds that
/// chance moves a blow, and those that a point of initiative is worth.
pub(super) const HEAD_START: f64 = 0.8;
pub(super) const TREMBLE_S: f64 = 0.6;
pub(super) const QUICK_S: f64 = 0.15;
/// Of a group: what its dexterity and its weight are worth for its initiative, and what everyone has.
pub(super) const GROUP_AGILITY: f64 = 0.5;
pub(super) const GROUP_INITIATIVE: f64 = 8.0;
/// Arrows stopped by a cover, against blows.
pub(super) const COVER_AT_CONTACT: f64 = 0.5;
/// A shot at someone who is already there, and a charge without a run.
pub(super) const GROUP_SHOT_AT_CONTACT: f64 = 0.55;
pub(super) const CHARGE_AT_CONTACT: f64 = 0.8;
/// What a group gives back to one that a friend helps, or after a counter-attack, won or lost.
pub(super) const RETURN_WHEN_FLANKED: f64 = 0.4;
pub(super) const RETURN_BY_COUNTER: [f64; 2] = [1.8, 0.3];
/// Of a blow that comes out of the woods.
pub(super) const AMBUSH_DAMAGE: f64 = 0.8;
/// What a slow cell is worth when a group chooses its way, and what it may owe to enter one.
pub(super) const SLOW_WEIGHT: f64 = 0.2;
pub(super) const LAST_STEP: f64 = 0.34;
/// A group in rout that is this far from any enemy is gone.
pub(super) const GONE_BEYOND: i32 = 5;
/// Someone cautious steps back under this part of their people.
pub(super) const CAUTIOUS_BELOW: f64 = 0.6;
