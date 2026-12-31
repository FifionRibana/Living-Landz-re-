//! Where the buildings stand. A place is chosen once and kept: see `shared::land`.

use bevy::math::Vec2;
use hexx::HexLayout;
use shared::constants::METRES_PER_UNIT;
use shared::grid::{GridCell, GridConfig};
use shared::ground::{in_water, to_ground, to_world};
use shared::kit::{BUILDINGS, Manner};
use shared::land::{Place, Rect, place};
use shared::{BuildingTypeEnum, TerrainChunkId};
use sqlx::Row;

use crate::database::client::DatabaseTables;
use crate::database::tables::{BuildingsTable, RoadSegmentsTable};
use crate::road::{RoadConfig, streets_around};
use crate::world::resources::WorldGlobalState;

/// The place of a new building, with the streets as they are now. Nothing for a dwelling.
/// A quay looks for a place with its back in the water, the others for dry land.
pub async fn choose_place(
    db: &DatabaseTables,
    global: &WorldGlobalState,
    layout: &HexLayout,
    kind: BuildingTypeEnum,
    cell: GridCell,
) -> Result<Option<Place>, String> {
    let Some(building) = BUILDINGS.get(&kind) else { return Ok(None) };
    let chunk = cell.to_chunk_id(layout);
    let segments = db.road_segments.load_road_segments_with_neighbors(chunk.x, chunk.y).await;
    let streets = streets_around(segments.map_err(|e| format!("Erreur DB: {e}"))?, &chunk);
    let shores = global.chunk_shores(&chunk);
    let center = layout.hex_to_world_pos(cell.to_hex());
    let wet = |p: Vec2| in_water(&shores, &chunk, center + to_world(p));
    place(layout, cell.to_hex(), kind, &streets, |front, back| {
        let dry_front = !front.into_iter().any(wet);
        dry_front && back.into_iter().all(|p| wet(p) == (building.manner == Manner::Water))
    })
    .map(Some)
    .ok_or_else(|| "Il n'y a pas la place entre les rues de cette case".to_string())
}

/// Gives a place to the buildings that have none: those built before the places existed.
pub async fn place_old_buildings(db: &DatabaseTables, global: &WorldGlobalState, grid: &GridConfig) {
    let rows = sqlx::query(
        "SELECT b.id, b.building_type_id, b.cell_q, b.cell_r FROM buildings.buildings_base b
         LEFT JOIN buildings.building_cells c ON c.building_id = b.id
         WHERE c.building_id IS NULL ORDER BY b.id",
    )
    .fetch_all(&db.pool)
    .await
    .expect("Run migrations/20261231_building_cells.sql first");
    let mut placed = 0;
    for row in rows {
        let (id, type_id): (i64, i32) = (row.get("id"), row.get("building_type_id"));
        let cell = GridCell { q: row.get("cell_q"), r: row.get("cell_r") };
        let Some(kind) = BuildingTypeEnum::from_id(type_id as i16) else { continue };
        let Some(place) = place_anyhow(db, global, &grid.layout, kind, cell).await else { continue };
        let mut pool = db.pool.acquire().await.expect("Failed to reach the database");
        BuildingsTable::insert_place(&mut pool, id as u64, cell, &place).await.expect("Failed to place a building");
        placed += 1;
    }
    if placed > 0 {
        tracing::info!("✓ {placed} buildings got their place");
    }
}

/// The place of a building that is there in any case.
pub async fn place_anyhow(
    db: &DatabaseTables,
    global: &WorldGlobalState,
    layout: &HexLayout,
    kind: BuildingTypeEnum,
    cell: GridCell,
) -> Option<Place> {
    choose_place(db, global, layout, kind, cell).await.unwrap_or_else(|reason| {
        tracing::warn!("{kind:?} on ({},{}): {reason}", cell.q, cell.r);
        Some(Place::anyhow(kind, cell.to_hex()))
    })
}

/// Why a street cannot go through these cells, if so. It would cut the land of a building,
/// which never moves; the houses of a dwelling make way.
pub async fn can_lay_street(db: &DatabaseTables, layout: &HexLayout, path: &[GridCell]) -> Result<(), String> {
    // Between two cells that do not touch, a street runs along two others.
    let beside = path.windows(2).filter(|p| !p[0].neighbors().contains(&p[1])).flat_map(|p| {
        let others = p[1].neighbors();
        p[0].neighbors().into_iter().filter(move |cell| others.contains(cell))
    });
    let cells: Vec<GridCell> = path.iter().copied().chain(beside).collect();
    let rows = sqlx::query(
        "SELECT b.building_type_id, c.* FROM buildings.building_cells c
         JOIN buildings.buildings_base b ON b.id = c.building_id
         WHERE (c.cell_q, c.cell_r) IN (SELECT * FROM unnest($1::int[], $2::int[]))",
    )
    .bind(cells.iter().map(|c| c.q).collect::<Vec<_>>())
    .bind(cells.iter().map(|c| c.r).collect::<Vec<_>>())
    .fetch_all(&db.pool)
    .await
    .map_err(|e| format!("Erreur DB: {e}"))?;
    let cut = rows.iter().any(|row| {
        let cell = GridCell { q: row.get("cell_q"), r: row.get("cell_r") };
        let kind = BuildingTypeEnum::from_id(row.get::<i32, _>("building_type_id") as i16);
        let kept = kind.zip(BuildingsTable::read_place(row)).map(|(kind, place)| place.kept(kind));
        path.contains(&cell) || kept.is_some_and(|kept| crosses(layout, path, cell, &kept))
    });
    match cut {
        true => Err("Un bâtiment est sur son trajet : tracez les rues avant de bâtir".to_string()),
        false => Ok(()),
    }
}

/// Whether a street between the centres of these cells touches some ground of another one.
fn crosses(layout: &HexLayout, path: &[GridCell], cell: GridCell, ground: &Rect) -> bool {
    let from = |c: &GridCell| to_ground(layout.hex_to_world_pos(c.to_hex()) - layout.hex_to_world_pos(cell.to_hex()));
    path.windows(2).any(|p| {
        let (a, b) = (from(&p[0]), from(&p[1]));
        let half = Vec2::new(a.distance(b) / 2.0, RoadConfig::default().half_width(1) * METRES_PER_UNIT);
        ground.touches(&Rect { center: (a + b) / 2.0, axis: (b - a).normalize(), half }, 0.0)
    })
}

/// Whether a cell is in a chunk or against it: the houses of this chunk make way for what is
/// built there.
pub fn is_near(cell: &GridCell, chunk: &TerrainChunkId) -> bool {
    let chunk_of = RoadSegmentsTable::cell_to_chunk_id;
    chunk_of(cell) == *chunk || cell.neighbors().iter().any(|c| chunk_of(c) == *chunk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::constants::{HEX_RATIO, HEX_SIZE};

    #[test]
    fn a_street_along_the_edge_of_a_cell_may_touch_what_is_built_there() {
        let layout = HexLayout::flat().with_scale(HEX_RATIO * HEX_SIZE);
        let start = GridCell { q: 4, r: 4 };
        let end = start.indirect_neighbors()[0];
        let between: Vec<_> = start.neighbors().into_iter().filter(|c| end.neighbors().contains(c)).collect();
        assert_eq!(between.len(), 2);
        let ground = |half: f32| Rect { center: Vec2::ZERO, axis: Vec2::X, half: Vec2::splat(half) };
        for cell in between {
            assert!(!crosses(&layout, &[start, end], cell, &ground(5.0)));
            assert!(crosses(&layout, &[start, end], cell, &ground(20.0)));
        }
    }
}
