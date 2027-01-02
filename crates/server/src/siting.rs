//! Where players may put something. The rule is in `shared::territory`: here is what the server
//! knows of the land, and what a domain is told about it.

use std::collections::{HashMap, HashSet};

use shared::farming::Field;
use shared::grid::{CellData, GridCell};
use shared::protocol::messages::{DomainMsg, EraseStreetMsg, Neighbour};
use shared::territory::{
    Land, Owner, Rank, Refusal, TERRITORY, Wanted, along, is_isolated, lay, lost_on_the_way, place,
};
use shared::{BiomeTypeEnum, BuildingData, BuildingTypeEnum, StreetData, TerrainChunkId};
use sqlx::PgConnection;

use crate::action_processor::ActionProcessor;
use crate::database::tables::{hold_land, load_fields};
use crate::networking::server::bridge::BridgeEvent;
use crate::road::{pieces_left, streets_around};
use crate::work::failed;
use crate::world::placement::can_grow;

/// The land of others is told this far from a domain, in cells.
const IN_SIGHT: i32 = 24;
/// No rank is asked for until domains can rise.
const ANY_RANK: Rank = Rank::City;

/// What stands in some chunks, and the cells their streets go through.
struct Ways {
    built: HashMap<GridCell, BuildingTypeEnum>,
    crossed: HashSet<GridCell>,
    /// The two ends of each piece of street.
    pieces: Vec<[GridCell; 2]>,
}

impl Ways {
    /// Enough to know whether a street reaches a building, and nothing else.
    fn land(&self, cell: &GridCell) -> Option<Land> {
        Some(Land {
            biome: BiomeTypeEnum::Undefined,
            owner: Owner::Us,
            built: self.built.get(cell).copied(),
            field: false,
            street: self.crossed.contains(cell),
        })
    }
}

/// The cells something is put on, and what the server knows around them.
pub(crate) struct Around {
    pub cells: HashMap<GridCell, CellData>,
    pub means: HashMap<TerrainChunkId, f64>,
    pub fields: HashMap<GridCell, Field>,
    pub streets: Vec<StreetData>,
    ways: Ways,
    /// Those who hold the land: ourselves, or the name of another.
    owners: HashMap<GridCell, Result<(), String>>,
}

impl Around {
    pub fn land(&self, cell: &GridCell) -> Option<Land> {
        Some(Land {
            biome: self.cells.get(cell)?.biome,
            owner: match self.owners.get(cell) {
                None => Owner::Nobody,
                Some(Ok(())) => Owner::Us,
                Some(Err(_)) => Owner::Another,
            },
            field: self.fields.contains_key(cell),
            ..self.ways.land(cell)?
        })
    }

    pub fn phrase(&self, cell: &GridCell, why: Refusal) -> String {
        why.phrase(self.owners.get(cell).and_then(|owner| owner.as_ref().err()).map_or("", String::as_str))
    }
}

fn around(chunks: &HashSet<TerrainChunkId>) -> HashSet<TerrainChunkId> {
    let beside = |chunk: &TerrainChunkId| {
        let TerrainChunkId { x, y } = *chunk;
        (-1..=1).flat_map(move |i| (-1..=1).map(move |j| TerrainChunkId { x: x + i, y: y + j }))
    };
    chunks.iter().flat_map(beside).collect()
}

fn columns(cells: impl IntoIterator<Item = GridCell>) -> (Vec<i32>, Vec<i32>) {
    cells.into_iter().map(|cell| (cell.q, cell.r)).unzip()
}

impl ActionProcessor {
    fn chunks_of<'a>(&self, cells: impl IntoIterator<Item = &'a GridCell>) -> HashSet<TerrainChunkId> {
        cells.into_iter().map(|cell| cell.to_chunk_id(&self.grid_config.layout)).collect()
    }

    /// The chunks of these cells and those that touch them, as a lord would find them.
    pub(crate) async fn look_around(
        &self,
        db: &mut PgConnection,
        lord: u64,
        cells: &[GridCell],
    ) -> Result<Around, String> {
        let here = self.chunks_of(cells);
        let (ways, streets) = self.ways_around(db, &here).await?;
        let mut found = Around {
            cells: HashMap::new(),
            means: HashMap::new(),
            fields: HashMap::new(),
            owners: HashMap::new(),
            streets,
            ways,
        };
        for chunk in around(&here) {
            found.means.insert(chunk, self.world.chunk_mean(&chunk));
            let known = self.db_tables.cells.load_chunk_cells(&chunk).await.map_err(|e| e.to_string())?;
            found.cells.extend(known.into_iter().map(|cell| (cell.cell, cell)));
            let fields = load_fields(db, chunk).await.map_err(failed)?;
            found.fields.extend(fields.into_iter().filter(|field| !field.is_left()).map(|field| (field.cell, field)));
        }
        // A cell on the edge is known by its two chunks.
        found.cells.retain(|_, data| found.means.contains_key(&data.chunk));
        let (q, r) = columns(found.cells.keys().copied());
        let owners: Vec<(i32, i32, bool, String)> = sqlx::query_as(
            "SELECT t.cell_q, t.cell_r, coalesce(o.leader_unit_id = $3, false), o.name
             FROM organizations.territory_cells t JOIN organizations.organizations o ON o.id = t.organization_id
             WHERE (t.cell_q, t.cell_r) IN (SELECT * FROM unnest($1::int[], $2::int[]))",
        )
        .bind(q)
        .bind(r)
        .bind(lord as i64)
        .fetch_all(db)
        .await
        .map_err(failed)?;
        let owner = |(q, r, ours, name)| (GridCell { q, r }, if ours { Ok(()) } else { Err(name) });
        found.owners = owners.into_iter().map(owner).collect();
        Ok(found)
    }

    /// What stands in these chunks and those that touch them, and their streets.
    async fn ways_around(
        &self,
        db: &mut PgConnection,
        chunks: &HashSet<TerrainChunkId>,
    ) -> Result<(Ways, Vec<StreetData>), String> {
        let wide = around(chunks);
        let built: Vec<(i32, i32, i32)> = sqlx::query_as(
            "SELECT cell_q, cell_r, building_type_id FROM buildings.buildings_base
             WHERE (chunk_x, chunk_y) IN (SELECT * FROM unnest($1::int[], $2::int[]))",
        )
        .bind(wide.iter().map(|chunk| chunk.x).collect::<Vec<_>>())
        .bind(wide.iter().map(|chunk| chunk.y).collect::<Vec<_>>())
        .fetch_all(db)
        .await
        .map_err(failed)?;
        let kind = |(q, r, id): (i32, i32, i32)| Some((GridCell { q, r }, BuildingTypeEnum::from_id(id as i16)?));
        let (mut streets, mut pieces) = (Vec::new(), HashSet::new());
        for chunk in chunks {
            // Those of the chunks beside come with them.
            let segments = self.db_tables.road_segments.load_road_segments_with_neighbors(chunk.x, chunk.y).await;
            let segments = segments.map_err(failed)?;
            let pairs = segments.iter().flat_map(|one| one.cell_path.windows(2));
            pieces.extend(pairs.map(|pair| [pair[0], pair[1]]));
            streets.extend(streets_around(segments, chunk));
        }
        let built = built.into_iter().filter_map(kind).collect();
        let crossed = pieces.iter().flatten().copied().collect();
        Ok((Ways { built, crossed, pieces: pieces.into_iter().collect() }, streets))
    }

    /// Why a lord cannot build on a cell, if so. What already stands there may grow without a
    /// street. Trees make way.
    pub async fn check_building(
        &self,
        db: &mut PgConnection,
        lord: u64,
        cell: GridCell,
        kind: BuildingTypeEnum,
    ) -> Result<(), String> {
        let around = self.look_around(db, lord, &[cell]).await?;
        if matches!(around.owners.get(&cell), Some(Ok(())) | None)
            && let Some(building) = self.db_tables.buildings.load_on(&cell).await?
        {
            return can_grow(&building, kind).map(|_| ());
        }
        let found = place(&cell, Wanted::Building(kind), ANY_RANK, &|cell| around.land(cell));
        found.map_err(|why| around.phrase(&cell, why))
    }

    /// Why a street cannot go through these cells, as far as the land goes.
    pub async fn check_street(&self, lord: u64, path: &[GridCell]) -> Result<(), String> {
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let around = self.look_around(&mut db, lord, path).await?;
        lay(path, &|cell| around.land(cell)).map_err(|(cell, why)| around.phrase(&cell, why))
    }

    /// How fast people work in a building, from the streets around it.
    pub async fn ease_of_way(&self, building: Option<&BuildingData>) -> Result<f64, String> {
        let Some((cell, kind)) = building.and_then(|one| Some((one.base_data.cell, one.to_building_type()?))) else {
            return Ok(1.0);
        };
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let (ways, _) = self.ways_around(&mut db, &self.chunks_of([&cell])).await?;
        let alone = is_isolated(&cell, kind, &|cell| ways.land(cell));
        Ok(if alone { TERRITORY.placement.isolated.work } else { 1.0 })
    }

    /// The time that a craft loses on the way to the nearest market of its domain, in part of the
    /// whole. Nothing as long as the domain has none.
    pub async fn lost_to_market(&self, cell: GridCell) -> Result<f64, String> {
        let domain: Option<i64> = sqlx::query_scalar(
            "SELECT organization_id FROM organizations.territory_cells WHERE cell_q = $1 AND cell_r = $2",
        )
        .bind(cell.q)
        .bind(cell.r)
        .fetch_optional(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        let Some(domain) = domain else { return Ok(0.0) };
        let markets = self.markets(domain).await?;
        let far = |market: &GridCell| market.to_hex().unsigned_distance_to(cell.to_hex());
        Ok(markets.iter().map(far).min().map_or(0.0, lost_on_the_way))
    }

    async fn markets(&self, domain: i64) -> Result<Vec<GridCell>, String> {
        let cells: Vec<(i32, i32)> = sqlx::query_as(
            "SELECT b.cell_q, b.cell_r FROM buildings.buildings_base b
             JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
             WHERE t.organization_id = $1 AND b.building_type_id = $2 AND b.is_built AND b.condition >= 1",
        )
        .bind(domain)
        .bind(i32::from(BuildingTypeEnum::PlaceMarche.to_id()))
        .fetch_all(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        Ok(cells.into_iter().map(|(q, r)| GridCell { q, r }).collect())
    }

    /// Takes away the street between two cells.
    pub async fn erase_street(&self, player_id: u64, asked: EraseStreetMsg) {
        if let Err(reason) = self.try_erase_street(player_id, asked).await {
            let reason = format!("La rue reste en place. {reason}");
            self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        }
    }

    async fn try_erase_street(&self, player_id: u64, asked: EraseStreetMsg) -> Result<(), String> {
        let lord = self.find_lord_unit_id(player_id).await?.ok_or("Aucun seigneur trouvé")?;
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        // Nobody builds along it meanwhile.
        hold_land(&mut tx).await.map_err(failed)?;
        let around = self.look_around(&mut tx, lord, &[asked.from, asked.to]).await?;
        let path = along(&around.ways.pieces, asked.from, asked.to).ok_or("Aucune rue ne relie ces deux cases")?;
        let owner = |cell: &GridCell| around.land(cell).map(|land| land.owner);
        if let Some(cell) = path.iter().find(|cell| owner(cell) == Some(Owner::Another)) {
            return Err(around.phrase(cell, Refusal::OtherDomain));
        }
        if !path.iter().any(|cell| owner(cell) == Some(Owner::Us)) {
            return Err(Refusal::Outside.phrase(""));
        }

        let mut segments = HashMap::new();
        for chunk in self.chunks_of(&path) {
            let found = self.db_tables.road_segments.load_road_segments_with_neighbors(chunk.x, chunk.y).await;
            segments.extend(found.map_err(failed)?.into_iter().map(|segment| (segment.id, segment)));
        }
        let mut chunks = HashSet::new();
        for segment in segments.into_values() {
            let Some(pieces) = pieces_left(&segment, &path) else { continue };
            chunks.extend(self.db_tables.road_segments.get_chunks_for_segment(segment.id).await.map_err(failed)?);
            // What is left first: a street is never lost by halves.
            for piece in pieces {
                self.db_tables.road_segments.save_road_segment(&piece).await.map_err(failed)?;
            }
            self.db_tables.road_segments.delete_road_segment(segment.id).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        tracing::info!("Player {player_id} erased a street of {} cells", path.len());
        self.show_streets(chunks).await;
        self.show_domains_near(&path, 0).await;
        Ok(())
    }

    /// Tells a player what their domain holds, who holds the land around and what lacks a street.
    pub async fn show_domain(&self, player_id: u64) {
        match self.land_of(player_id).await {
            Ok(domain) => self.bridge_sender.send(BridgeEvent::SendDomain { player_id, domain }),
            Err(e) => tracing::error!("Domain of player {player_id} not sent: {e}"),
        }
    }

    /// The same for all those whose domain has a cell so near one of these.
    pub async fn show_domains_near(&self, cells: &[GridCell], distance: i32) {
        // Dwellings depend on streets a few cells away.
        let distance = distance.max(TERRITORY.placement.dwelling_depth as i32);
        let (q, r) = columns(cells.iter().copied());
        let players: Result<Vec<i64>, _> = sqlx::query_scalar(
            "SELECT DISTINCT u.player_id FROM unnest($1::int[], $2::int[]) AS c (q, r)
             JOIN organizations.territory_cells t
               ON t.cell_q BETWEEN c.q - $3 AND c.q + $3 AND t.cell_r BETWEEN c.r - $3 AND c.r + $3
             JOIN organizations.organizations o ON o.id = t.organization_id
             JOIN units.units u ON u.id = o.leader_unit_id
             WHERE u.player_id IS NOT NULL",
        )
        .bind(q)
        .bind(r)
        .bind(distance)
        .fetch_all(&self.db_tables.pool)
        .await;
        match players {
            Ok(players) => {
                for player in players {
                    self.show_domain(player as u64).await;
                }
            }
            Err(e) => tracing::error!("Domains near {cells:?} not told: {e}"),
        }
    }

    /// After a founding or an end: all those who may have this land in sight.
    /// One cell of it stands for all.
    pub async fn show_land_taken(&self, cell: GridCell) {
        self.show_domains_near(&[cell], 2 * IN_SIGHT).await;
    }

    pub(crate) async fn land_of(&self, player_id: u64) -> Result<DomainMsg, String> {
        let pool = &self.db_tables.pool;
        let domain: Option<i64> = sqlx::query_scalar(
            "SELECT o.id FROM organizations.organizations o JOIN units.units u ON u.id = o.leader_unit_id
             WHERE u.player_id = $1 AND u.is_lord LIMIT 1",
        )
        .bind(player_id as i64)
        .fetch_optional(pool)
        .await
        .map_err(failed)?;
        let Some(domain) = domain else { return Ok(DomainMsg::default()) };
        let cells = self.db_tables.organizations.load_territory_cells(domain as u64).await?;
        let beside: Vec<(String, i32, i32)> = sqlx::query_as(
            "WITH home AS (SELECT min(cell_q) - $2 AS west, max(cell_q) + $2 AS east,
                                  min(cell_r) - $2 AS south, max(cell_r) + $2 AS north
                           FROM organizations.territory_cells WHERE organization_id = $1)
             SELECT o.name, t.cell_q, t.cell_r FROM home
             JOIN organizations.territory_cells t
               ON t.cell_q BETWEEN west AND east AND t.cell_r BETWEEN south AND north
             JOIN organizations.organizations o ON o.id = t.organization_id
             WHERE o.id <> $1 ORDER BY o.id",
        )
        .bind(domain)
        .bind(IN_SIGHT)
        .fetch_all(pool)
        .await
        .map_err(failed)?;
        let mut others: Vec<Neighbour> = Vec::new();
        for (name, q, r) in beside {
            match others.last_mut().filter(|other| other.name == name) {
                Some(other) => other.cells.push(GridCell { q, r }),
                None => others.push(Neighbour { name, cells: vec![GridCell { q, r }] }),
            }
        }

        let mut db = pool.acquire().await.map_err(failed)?;
        let (ways, _) = self.ways_around(&mut db, &self.chunks_of(&cells)).await?;
        let ours: HashSet<_> = cells.iter().collect();
        let built = ways.built.iter().filter(|(cell, _)| ours.contains(cell));
        let isolated = built.filter(|&(cell, kind)| is_isolated(cell, *kind, &|cell| ways.land(cell)));
        let mut isolated: Vec<_> = isolated.map(|(cell, kind)| (*cell, kind.to_id())).collect();
        isolated.sort_by_key(|(cell, _)| (cell.q, cell.r));
        Ok(DomainMsg { markets: self.markets(domain).await?, cells, others, isolated })
    }
}
