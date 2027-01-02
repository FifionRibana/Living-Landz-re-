use bevy::prelude::*;
use shared::{constants, RoadCategory, RoadType, StreetData, TerrainChunkId, grid::GridCell};

// ============================================================================
// CONFIGURATION GLOBALE
// ============================================================================

/// Configuration du système de routes (Resource Bevy)
#[derive(Resource, Clone)]
pub struct RoadConfig {
    // --- Dimensions ---
    /// Résolution de la texture SDF des routes (adaptée au chunk)
    pub sdf_resolution: UVec2,
    /// Taille du chunk en unités monde (utilise les constantes existantes)
    pub chunk_size: Vec2,

    // --- Largeurs ---
    /// Largeur de base d'une route (unités monde / pixels)
    pub base_width: f32,
    /// Largeur additionnelle par niveau d'importance
    pub width_per_importance: f32,

    // --- Ornières (routes importantes) ---
    /// Décalage de l'ornière gauche par rapport au centre
    pub track_offset_left: f32,
    /// Décalage de l'ornière droite (légèrement différent pour asymétrie)
    pub track_offset_right: f32,
    /// Largeur des ornières
    pub track_width: f32,
    /// Seuil d'importance pour afficher les ornières doubles
    pub double_track_threshold: u8,

    // --- Intersections ---
    /// Rayon de base d'une intersection
    pub intersection_base_radius: f32,
    /// Rayon additionnel par connexion
    pub intersection_radius_per_connection: f32,
    /// Angle minimum (radians) pour considérer une fourche vs continuation
    pub fork_angle_threshold: f32,
    /// Facteur de lissage pour l'union route/intersection (smooth min)
    pub intersection_smoothness: f32,

    // --- Rendu visuel ---
    /// Couleur terre claire (centre de la route) - RGB normalisé
    pub color_light: Vec3,
    /// Couleur terre sombre (bords de la route)
    pub color_dark: Vec3,
    /// Couleur des ornières (encore plus sombre)
    pub color_tracks: Vec3,
    /// Largeur de la transition douce vers l'herbe
    pub edge_softness: f32,
    /// Fréquence du bruit pour les bords organiques
    pub noise_frequency: f32,
    /// Amplitude du bruit
    pub noise_amplitude: f32,

    // --- Spline / Lissage ---
    /// Nombre de cellules avant/après à régénérer lors de l'ajout d'un segment
    /// 0 = juste le nouveau segment, 1 = 1 cellule avant + nouveau segment, etc.
    /// Permet d'obtenir des courbes plus lisses avec Catmull-Rom
    pub smoothing_influence: usize,
    /// Nombre d'échantillons par segment de cellule
    pub samples_per_segment: usize,
}

impl Default for RoadConfig {
    fn default() -> Self {
        Self {
            // Résolution du SDF (1024x1024 pour une meilleure qualité visuelle)
            sdf_resolution: UVec2::new(1024, 1024),
            chunk_size: constants::CHUNK_SIZE,

            base_width: 4.0,  // Réduit pour ne pas prendre toute la case
            width_per_importance: 1.5,  // Réduit proportionnellement

            track_offset_left: 1.0,  // Réduit proportionnellement
            track_offset_right: 1.25,  // Réduit proportionnellement
            track_width: 0.5,  // Réduit proportionnellement
            double_track_threshold: 2,

            intersection_base_radius: 6.0,  // Réduit proportionnellement
            intersection_radius_per_connection: 2.0,  // Réduit proportionnellement
            fork_angle_threshold: 0.4,  // ~23 degrés
            intersection_smoothness: 3.0,

            color_light: Vec3::new(0.76, 0.70, 0.55),
            color_dark: Vec3::new(0.55, 0.48, 0.38),
            color_tracks: Vec3::new(0.40, 0.35, 0.28),
            edge_softness: 2.0,
            noise_frequency: 0.15,
            noise_amplitude: 3.0,

            smoothing_influence: 2,  // Régénérer 2 cellules avant/après pour un lissage optimal
            samples_per_segment: 8,  // 8 points entre chaque paire de cellules
        }
    }
}

impl RoadConfig {
    /// From the middle of a road to its edge, in world units.
    pub fn half_width(&self, importance: u8) -> f32 {
        self.base_width + importance as f32 * self.width_per_importance
    }
}

// ============================================================================
// DONNÉES DES ROUTES (côté serveur)
// ============================================================================

/// Un segment de route côté serveur
#[derive(Clone, Debug)]
pub struct RoadSegment {
    /// ID du segment (provient de la DB)
    pub id: i64,

    /// Cellule de départ
    pub start_cell: GridCell,

    /// Cellule d'arrivée
    pub end_cell: GridCell,

    /// Chemin complet de cellules traversées (du début à la fin)
    pub cell_path: Vec<GridCell>,

    /// Points de passage formant une polyline (coordonnées monde)
    /// Généré à partir de cell_path avec une spline continue
    pub points: Vec<Vec2>,

    /// Importance du segment (0-3)
    pub importance: u8,

    /// Type de route (catégorie + variante)
    pub road_type: RoadType,
}

impl RoadSegment {
    /// The pieces of street for the network, one per pair of cells. The line goes through the
    /// centre of every cell: it is cut at the point closest to each.
    fn streets(&self, config: &RoadConfig) -> Vec<StreetData> {
        let mut from = 0;
        self.cell_path
            .windows(2)
            .enumerate()
            .filter_map(|(i, cells)| {
                let to = if i + 2 == self.cell_path.len() {
                    self.points.len().checked_sub(1)?
                } else {
                    let center = cell_center(&cells[1]);
                    let ahead = self.points.iter().enumerate().skip(from + 1);
                    ahead.min_by(|(_, a), (_, b)| {
                        a.distance_squared(center).total_cmp(&b.distance_squared(center))
                    })?.0
                };
                let mut points: Vec<[f32; 2]> = self.points.get(from..=to)?.iter().map(|p| p.to_array()).collect();
                from = to;
                let mut cells = [cells[0], cells[1]];
                if (cells[1].q, cells[1].r) < (cells[0].q, cells[0].r) {
                    cells.reverse();
                    points.reverse();
                }
                (points.len() > 1).then(|| StreetData {
                    cells,
                    points,
                    width: 2.0 * config.half_width(self.importance),
                    paved: self.road_type.category != RoadCategory::DirtPath,
                })
            })
            .collect()
    }

    /// Retourne la direction au départ du segment (normalisée)
    pub fn start_direction(&self) -> Vec2 {
        if self.points.len() >= 2 {
            (self.points[1] - self.points[0]).normalize_or_zero()
        } else {
            Vec2::X
        }
    }

    /// Retourne la direction à la fin du segment (normalisée, pointant vers l'intérieur)
    pub fn end_direction(&self) -> Vec2 {
        let n = self.points.len();
        if n >= 2 {
            (self.points[n - 2] - self.points[n - 1]).normalize_or_zero()
        } else {
            Vec2::X
        }
    }
}

/// What is left of a segment without the pieces of this way, if it loses some.
pub fn pieces_left(segment: &RoadSegment, way: &[GridCell]) -> Option<Vec<RoadSegment>> {
    let gone = |pair: &[GridCell]| way.windows(2).any(|w| w == pair || (w[0] == pair[1] && w[1] == pair[0]));
    let mut left = vec![vec![*segment.cell_path.first()?]];
    for pair in segment.cell_path.windows(2) {
        match gone(pair) {
            true => left.push(vec![pair[1]]),
            false => left.last_mut()?.push(pair[1]),
        }
    }
    if left.len() == 1 {
        return None;
    }
    let config = RoadConfig::default();
    let segment_of = |cells: Vec<GridCell>| {
        let centers: Vec<Vec2> = cells.iter().map(cell_center).collect();
        RoadSegment {
            id: 0,
            start_cell: cells[0],
            end_cell: cells[cells.len() - 1],
            points: super::generate_path_spline(&centers, config.samples_per_segment),
            cell_path: cells,
            importance: segment.importance,
            road_type: segment.road_type.clone(),
        }
    };
    Some(left.into_iter().filter(|cells| cells.len() > 1).map(segment_of).collect())
}

/// The streets in a chunk and up to two cells around it: the houses near its edge depend on
/// them.
pub fn streets_around(mut segments: Vec<RoadSegment>, chunk: &TerrainChunkId) -> Vec<StreetData> {
    let config = RoadConfig::default();
    let around = Rect::from_corners(Vec2::ZERO, constants::CHUNK_SIZE).inflate(3.0 * constants::HEX_SIZE);
    let origin = Vec2::new(chunk.x as f32, chunk.y as f32) * constants::CHUNK_SIZE;

    // Two segments may share a pair of cells: the oldest one wins, for every chunk alike.
    segments.sort_by_key(|segment| segment.id);
    let mut streets: Vec<StreetData> = segments.iter().flat_map(|segment| segment.streets(&config)).collect();
    streets.sort_by_key(|street| street.cells.map(|cell| (cell.q, cell.r)));
    streets.dedup_by_key(|street| street.cells);
    streets.retain(|street| street.points.iter().any(|p| around.contains(Vec2::from(*p) - origin)));
    streets
}

fn cell_center(cell: &GridCell) -> Vec2 {
    hexx::HexLayout::flat()
        .with_scale(constants::HEX_RATIO * constants::HEX_SIZE)
        .hex_to_world_pos(cell.to_hex())
}

// ============================================================================
// INTERSECTIONS
// ============================================================================

/// Type d'intersection basé sur le nombre et l'angle des connexions
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntersectionType {
    /// Terminus (1 seule connexion)
    Terminus,
    /// 2 connexions alignées (angle ~180°)
    Continuation,
    /// 2 connexions en angle
    Fork,
    /// 3 connexions
    Junction,
    /// 4 connexions
    Crossroad,
    /// 5+ connexions
    Plaza,
}

impl IntersectionType {
    /// Détermine le type basé sur les directions des routes connectées
    pub fn classify(directions: &[Vec2], fork_angle_threshold: f32) -> Self {
        match directions.len() {
            0 | 1 => Self::Terminus,
            2 => {
                let dot = directions[0].dot(directions[1]);
                if dot < -fork_angle_threshold.cos() {
                    Self::Continuation
                } else {
                    Self::Fork
                }
            }
            3 => Self::Junction,
            4 => Self::Crossroad,
            _ => Self::Plaza,
        }
    }

    /// Retourne le facteur multiplicateur de rayon pour ce type
    pub fn radius_factor(&self) -> f32 {
        match self {
            Self::Terminus => 0.5,
            Self::Continuation => 0.8,
            Self::Fork => 1.0,
            Self::Junction => 1.3,
            Self::Crossroad => 1.5,
            Self::Plaza => 2.0,
        }
    }
}

/// Données d'une intersection calculée
#[derive(Clone, Debug)]
pub struct Intersection {
    /// Position dans l'espace monde
    pub position: Vec2,

    /// Cellule hexagonale
    pub cell: GridCell,

    /// Type d'intersection détecté
    pub intersection_type: IntersectionType,

    /// Directions normalisées vers chaque route connectée
    pub connected_directions: Vec<Vec2>,

    /// Rayon calculé de la placette
    pub radius: f32,

    /// Importance maximale des routes connectées
    pub importance: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::road::generate_path_spline;

    fn segment(id: i64, path: &[(i32, i32)]) -> RoadSegment {
        let cell_path: Vec<GridCell> = path.iter().map(|&(q, r)| GridCell { q, r }).collect();
        let centers: Vec<Vec2> = cell_path.iter().map(cell_center).collect();
        RoadSegment {
            id,
            start_cell: cell_path[0],
            end_cell: cell_path[cell_path.len() - 1],
            points: generate_path_spline(&centers, 8),
            cell_path,
            importance: 1,
            road_type: RoadType::default(),
        }
    }

    const ORIGIN: TerrainChunkId = TerrainChunkId { x: 0, y: 0 };

    #[test]
    fn a_street_is_cut_at_the_cells() {
        let streets = streets_around(vec![segment(1, &[(5, 1), (4, 2), (3, 3), (3, 4)])], &ORIGIN);
        assert_eq!(streets.len(), 3);
        for street in &streets {
            assert_eq!(street.points.len(), 9);
            for (cell, end) in street.cells.iter().zip([street.points[0], street.points[8]]) {
                assert!(cell_center(cell).distance(end.into()) < 0.01);
            }
            assert!((street.cells[0].q, street.cells[0].r) < (street.cells[1].q, street.cells[1].r));
        }
    }

    #[test]
    fn a_longer_street_keeps_the_pieces_far_from_its_end() {
        let path = [(3, 3), (4, 3), (5, 2), (6, 2), (7, 1)];
        let short = streets_around(vec![segment(1, &path[..4])], &ORIGIN);
        let long = streets_around(vec![segment(2, &path)], &ORIGIN);
        assert_eq!(short[..2], long[..2]);
        assert_ne!(short[2], long[2]);
    }

    #[test]
    fn a_street_erased_in_its_middle_leaves_both_ends() {
        let whole = segment(1, &[(3, 3), (4, 3), (5, 2), (6, 2), (7, 1)]);
        let at = |i: usize| whole.cell_path[i];
        let paths = |way: &[GridCell]| {
            let left = pieces_left(&whole, way)?;
            assert!(left.iter().all(|one| one.start_cell == one.cell_path[0] && one.points.len() > 8));
            Some(left.into_iter().map(|one| one.cell_path).collect::<Vec<_>>())
        };
        assert_eq!(paths(&[at(3), at(2)]), Some(vec![vec![at(0), at(1), at(2)], vec![at(3), at(4)]]));
        assert_eq!(paths(&[at(2), at(3), at(4)]), Some(vec![vec![at(0), at(1), at(2)]]));
        assert_eq!(paths(&whole.cell_path), Some(vec![]));
        assert_eq!(paths(&[at(0), at(2)]), None);
    }

    #[test]
    fn two_chunks_agree_on_the_streets_between_them() {
        // Along the edge between the chunks 0 and 1, twice on the same pair.
        let segments = vec![segment(2, &[(16, 0), (17, -1)]), segment(1, &[(15, 1), (16, 0), (17, -1), (18, -1)])];
        let left = streets_around(segments.clone(), &ORIGIN);
        let right = streets_around(segments, &TerrainChunkId { x: 1, y: 0 });
        assert_eq!(left, right);
        assert_eq!(left.len(), 3);
        assert!(streets_around(vec![segment(1, &[(16, 0), (17, -1)])], &TerrainChunkId { x: 3, y: 0 }).is_empty());
    }
}
