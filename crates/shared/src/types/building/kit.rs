//! What each building is made of: assets/data/batiments.json, read and checked at the start.
//! To add a building is to add an entry there. The keys of the file are in French, as in
//! docs/batiments/regles.md.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy::math::Vec2;
use bincode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::BuildingTypeEnum;

const FILE: &str = include_str!("../../../../../assets/data/batiments.json");

pub type Rgb = [f32; 3];

const fn rgb(hex: u32) -> Rgb {
    [
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    ]
}

#[derive(Clone, Copy, PartialEq, Debug, Encode, Decode, Serialize, Deserialize)]
pub enum Wall {
    #[serde(rename = "calcaire")]
    Limestone,
    #[serde(rename = "gres")]
    Sandstone,
    #[serde(rename = "basalte")]
    Basalt,
    #[serde(rename = "granite")]
    Granite,
    #[serde(rename = "brique")]
    Brick,
    #[serde(rename = "bois")]
    Wood,
    #[serde(rename = "colombage")]
    HalfTimber,
}

impl Wall {
    pub fn named(name: &str) -> Option<Self> {
        Self::deserialize(Value::from(name)).ok()
    }

    /// Its name in the atlas and in the database.
    pub fn piece(self) -> &'static str {
        match self {
            Self::Limestone => "calcaire",
            Self::Sandstone => "gres",
            Self::Basalt => "basalte",
            Self::Granite => "granite",
            Self::Brick => "brique",
            Self::Wood => "bois",
            Self::HalfTimber => "colombage",
        }
    }

    /// For the small faces that have no piece of their own.
    pub fn color(self) -> Rgb {
        match self {
            Self::Limestone => rgb(0xd9d0ba),
            Self::Sandstone => rgb(0xbb9c70),
            Self::Basalt => rgb(0x57585c),
            Self::Granite => rgb(0xa39a95),
            Self::Brick => rgb(0x9c5f49),
            Self::Wood => rgb(0x8d7356),
            Self::HalfTimber => rgb(0xd0bd98),
        }
    }

    /// The piece and the colour of a large wall without a window. It is never half-timbered:
    /// rubble instead.
    pub fn bare(self) -> (&'static str, Rgb) {
        match self {
            Self::Brick => ("nu/brique", self.color()),
            Self::Wood => ("nu/planche", self.color()),
            Self::HalfTimber => ("nu/pierre", rgb(0xa39a8b)),
            _ => ("nu/pierre", self.color()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Encode, Decode, Serialize, Deserialize)]
pub enum Roof {
    #[serde(rename = "tuile")]
    Tile,
    #[serde(rename = "ardoise")]
    Slate,
    #[serde(rename = "chaume")]
    Thatch,
    #[serde(rename = "bardeau")]
    Shingle,
}

impl Roof {
    pub fn named(name: &str) -> Option<Self> {
        Self::deserialize(Value::from(name)).ok()
    }

    /// Its name in the atlas and in the database.
    pub fn piece(self) -> &'static str {
        match self {
            Self::Tile => "tuile",
            Self::Slate => "ardoise",
            Self::Thatch => "chaume",
            Self::Shingle => "bardeau",
        }
    }

    pub fn color(self) -> Rgb {
        match self {
            Self::Tile => rgb(0x81483a),
            Self::Slate => rgb(0x4a545d),
            Self::Thatch => rgb(0x968150),
            Self::Shingle => rgb(0x5c4434),
        }
    }

    pub fn slope(self) -> f32 {
        match self {
            Self::Tile => 0.86,
            Self::Slate | Self::Thatch => 1.10,
            Self::Shingle => 1.0,
        }
    }
}

/// Matters whose colour never depends on the building site.
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub enum Matter {
    #[serde(rename = "terre")]
    Earth,
    #[serde(rename = "plomb")]
    Lead,
    #[serde(rename = "cuivre")]
    Copper,
    #[serde(rename = "toile")]
    Canvas,
    #[serde(rename = "herbe")]
    Grass,
    #[serde(rename = "planche")]
    Plank,
    #[serde(rename = "brique")]
    Brick,
    #[serde(rename = "pierre")]
    Stone,
    #[serde(rename = "charbon")]
    Charcoal,
    #[serde(rename = "bois_clair")]
    PaleWood,
}

impl Matter {
    pub fn color(self) -> Rgb {
        match self {
            Self::Earth => rgb(0x8a7258),
            Self::Lead => rgb(0x79877c),
            Self::Copper => rgb(0xb87a4c),
            Self::Canvas => rgb(0xcdbb95),
            Self::Grass => rgb(0x8a9a62),
            Self::Plank => rgb(0x94785a),
            Self::Brick => rgb(0xa5694f),
            Self::Stone => rgb(0xa29b90),
            Self::Charcoal => rgb(0x5d5349),
            Self::PaleWood => rgb(0xc7a574),
        }
    }
}

/// What covers a piece.
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(try_from = "String")]
pub enum Cover {
    Roof(Roof),
    Matter(Matter),
}

impl TryFrom<String> for Cover {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        let name = Value::from(name);
        Roof::deserialize(&name)
            .map(Self::Roof)
            .or_else(|_| Matter::deserialize(&name).map(Self::Matter))
            .map_err(|_| format!("unknown roof {name}"))
    }
}

/// What the ground floor shows on the street.
#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
pub enum Front {
    #[default]
    #[serde(rename = "logis")]
    Home,
    #[serde(rename = "boutique")]
    Shop,
    #[serde(rename = "atelier")]
    Workshop,
    #[serde(rename = "passage")]
    Passage,
    #[serde(rename = "remise")]
    Shed,
    #[serde(rename = "arcade")]
    Arcade,
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
pub enum Ridge {
    /// Along the street.
    #[default]
    #[serde(rename = "rue")]
    Along,
    /// Gable on the street.
    #[serde(rename = "pignon")]
    Gable,
    /// Four slopes.
    #[serde(rename = "croupe")]
    Hipped,
}

/// The top of a volume or of a round piece.
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub enum Top {
    /// Two slopes, the ridge along the street.
    #[serde(rename = "pans")]
    Slopes,
    /// Two slopes, the gable on the street.
    #[serde(rename = "pignon")]
    Gable,
    #[serde(rename = "croupe")]
    Hipped,
    #[serde(rename = "appentis")]
    LeanTo,
    #[serde(rename = "plat")]
    Flat,
    #[serde(rename = "creneaux")]
    Battlements,
    #[serde(rename = "cone")]
    Cone,
    #[serde(rename = "dome")]
    Dome,
    #[serde(rename = "trou")]
    Hole,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub enum PieceKind {
    /// A house of the kit.
    #[serde(rename = "corps")]
    House,
    /// A roof on posts.
    #[serde(rename = "halle")]
    Hall,
    /// Walls with stained glass.
    #[serde(rename = "nef")]
    Nave,
    /// Any square volume: steeple, chimney, headframe, tent.
    #[serde(rename = "tour")]
    Tower,
    /// Oven, silo, well, dome.
    #[serde(rename = "rond")]
    Round,
    #[serde(rename = "pile")]
    Stack,
    #[serde(rename = "bassin")]
    Basin,
    /// A picture that stands.
    #[serde(rename = "objet")]
    Object,
    #[serde(rename = "cloture")]
    Fence,
    /// Those of the mill.
    #[serde(rename = "ailes")]
    Sails,
    /// Beaten earth or paving, flat.
    #[serde(rename = "sol")]
    Ground,
}

/// A piece of a building, in metres: x goes along the street from the middle of the plot, y
/// away from the street.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    #[serde(rename = "q")]
    pub kind: PieceKind,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    /// Its foot, above the ground.
    #[serde(default)]
    pub z: f32,
    #[serde(rename = "l", default = "one")]
    pub width: f32,
    #[serde(rename = "p", default = "one")]
    pub depth: f32,
    #[serde(rename = "h", default = "three")]
    pub height: f32,
    #[serde(rename = "r", default)]
    pub radius: f32,
    #[serde(rename = "r2")]
    pub top_radius: Option<f32>,
    /// Of the cone or the dome.
    #[serde(rename = "ht")]
    pub top_height: Option<f32>,
    #[serde(rename = "et", default = "single")]
    pub floors: u32,
    #[serde(rename = "rdc", default)]
    pub front: Front,
    #[serde(rename = "faite", default)]
    pub ridge: Ridge,
    #[serde(rename = "lucarnes", default)]
    pub dormers: u32,
    #[serde(rename = "enseigne")]
    pub sign: Option<String>,
    /// Where a house looks: 0 the street, 1 the right, 2 the back, 3 the left.
    #[serde(default)]
    pub face: u8,
    /// Written only when it does not depend on the building site, as the roof.
    #[serde(rename = "murs")]
    pub wall: Option<Wall>,
    #[serde(rename = "toit")]
    pub roof: Option<Cover>,
    #[serde(rename = "forme")]
    pub top: Option<Top>,
    #[serde(rename = "pente")]
    pub slope: Option<f32>,
    #[serde(rename = "c")]
    pub color: Option<Matter>,
    /// The piece of the atlas on its walls.
    #[serde(rename = "cel")]
    pub cell: Option<String>,
    /// 1 for the mouth of an oven.
    #[serde(rename = "bouche", default)]
    pub mouth: u8,
    #[serde(rename = "portail", default)]
    pub portal: u8,
    /// How high its smoke comes out.
    #[serde(rename = "fumee")]
    pub smoke: Option<f32>,
    /// Which object, or which ground.
    #[serde(rename = "quoi", default)]
    pub what: String,
    /// Of an object, 1 for its usual size.
    #[serde(rename = "s", default = "one")]
    pub scale: f32,
    #[serde(rename = "pts", default)]
    pub points: Vec<[f32; 2]>,
}

fn one() -> f32 {
    1.0
}
fn three() -> f32 {
    3.0
}
fn single() -> u32 {
    1
}

impl Piece {
    /// The ground it takes: along the street, then away from it.
    pub fn footprint(&self) -> Vec2 {
        match self.kind {
            PieceKind::Round => Vec2::splat(2.0 * self.radius),
            PieceKind::Object => Vec2::new(1.6, 0.6),
            _ if self.face % 2 == 1 => Vec2::new(self.depth, self.width),
            _ => Vec2::new(self.width, self.depth),
        }
    }

    fn check(&self) -> Result<(), String> {
        let missing = |key: &str| Err(format!("a piece of this kind needs \"{key}\""));
        match self.kind {
            PieceKind::Round | PieceKind::Sails if self.radius <= 0.0 => missing("r"),
            PieceKind::Object if self.what.is_empty() => missing("quoi"),
            PieceKind::Ground if !matches!(self.what.as_str(), "terre" | "pave") => {
                Err(format!("unknown ground \"{}\"", self.what))
            }
            PieceKind::Fence if self.points.len() < 2 => missing("pts"),
            PieceKind::House if self.floors == 0 => missing("et"),
            PieceKind::House if matches!(self.roof, Some(Cover::Matter(_))) => {
                Err("a house needs a roof of the kit".into())
            }
            _ if self.face > 3 => Err(format!("no side {} in a house", self.face)),
            _ => Ok(()),
        }
    }
}

/// Where a building belongs.
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub enum Manner {
    /// Among the houses.
    #[serde(rename = "maison")]
    House,
    #[serde(rename = "terrain")]
    Yard,
    /// Away from the dwellings.
    #[serde(rename = "ecart")]
    Apart,
    #[serde(rename = "public")]
    Public,
    /// At the edge of the water.
    #[serde(rename = "eau")]
    Water,
    #[serde(rename = "defense")]
    Defense,
}

#[derive(Debug)]
pub struct Building {
    pub manner: Manner,
    /// For each size, the pieces it adds to the one before.
    pub sizes: [Vec<Piece>; 3],
    /// Its main body, alone on the street: all there is when the cell has no room for more.
    pub alone: Piece,
}

/// Read at the first use. The game does not start with a file that has a mistake.
pub static BUILDINGS: LazyLock<HashMap<BuildingTypeEnum, Building>> =
    LazyLock::new(|| read(FILE).unwrap_or_else(|e| panic!("assets/data/batiments.json: {e}")));

/// The pieces of a building of size 1 to 3, in the order they are built; its main body only for
/// 0. None for a dwelling or a work drawn from cell to cell.
pub fn pieces(kind: BuildingTypeEnum, size: usize) -> impl Iterator<Item = &'static Piece> {
    let building = BUILDINGS.get(&kind);
    let alone = building.filter(|_| size == 0).map(|b| &b.alone);
    let sizes = building.into_iter().flat_map(move |b| b.sizes.iter().take(size)).flatten();
    alone.into_iter().chain(sizes)
}

fn read(file: &str) -> Result<HashMap<BuildingTypeEnum, Building>, String> {
    #[derive(Deserialize)]
    struct File {
        batiments: HashMap<String, Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        id: i16,
        facon: Manner,
        tailles: [Vec<Value>; 3],
    }
    let file: File = serde_json::from_str(file).map_err(|e| e.to_string())?;
    let mut buildings = HashMap::new();
    for (name, entry) in file.batiments {
        let kind = BuildingTypeEnum::from_id(entry.id)
            .ok_or_else(|| format!("{name}: no building has the number {}", entry.id))?;
        let mut sizes: [Vec<Piece>; 3] = Default::default();
        for (i, values) in entry.tailles.into_iter().enumerate() {
            for (j, value) in values.into_iter().enumerate() {
                let at = |e: String| format!("{name}, size {}, piece {}: {e}", i + 1, j + 1);
                let piece = Piece::deserialize(value).map_err(|e| at(e.to_string()))?;
                piece.check().map_err(at)?;
                sizes[i].push(piece);
            }
        }
        let body = sizes[0].iter().find(|p| !matches!(p.kind, PieceKind::Ground | PieceKind::Fence));
        let mut alone = body.ok_or_else(|| format!("{name}, size 1: nothing stands there"))?.clone();
        (alone.x, alone.y) = (0.0, alone.footprint().y / 2.0);
        if buildings.insert(kind, Building { manner: entry.facon, sizes, alone }).is_some() {
            return Err(format!("{name}: the number {} is there twice", entry.id));
        }
    }
    Ok(buildings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BuildingCategoryEnum;

    #[test]
    fn every_building_of_the_menu_has_its_pieces() {
        assert_eq!(BUILDINGS.len(), 47);
        for kind in BuildingTypeEnum::iter() {
            let dwelling = kind.category() == BuildingCategoryEnum::Residential
                && kind != BuildingTypeEnum::Campement;
            let drawn = kind.is_buildable() && !dwelling;
            assert_eq!(pieces(kind, 1).count() > 0, drawn, "{kind:?}");
        }
    }

    #[test]
    fn a_larger_size_only_adds() {
        for kind in BUILDINGS.keys() {
            for size in 1..3 {
                let (small, large) = (pieces(*kind, size), pieces(*kind, size + 1));
                assert!(small.zip(large).all(|(a, b)| a == b), "{kind:?}");
                assert!(pieces(*kind, size).count() <= pieces(*kind, size + 1).count());
            }
        }
    }

    #[test]
    fn a_mistake_is_named() {
        let error = |id: i16, piece: &str| {
            let file = format!(r#"{{"batiments": {{"forge": {{"id": {id}, "facon": "terrain", "tailles": [[], [{piece}], []]}}}}}}"#);
            read(&file).unwrap_err()
        };
        for (id, piece, words) in [
            (240, r#"{"q": "toure"}"#, "forge, size 2, piece 1: unknown variant `toure`"),
            (240, r#"{"q": "tour", "toit": "or"}"#, "unknown roof \"or\""),
            (240, r#"{"q": "tour", "haut": 3}"#, "unknown field `haut`"),
            (240, r#"{"q": "rond"}"#, "needs \"r\""),
            (241, "", "no building has the number 241"),
        ] {
            let error = error(id, piece);
            assert!(error.contains(words), "{error}");
        }
    }
}
