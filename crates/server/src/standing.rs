//! The guard of the parcels, and the rank of the domains. The rules are in `shared::territory`.

use std::collections::{HashMap, HashSet, VecDeque};

use shared::grid::{GridCell, hex_distance};
use shared::protocol::standing::{ParcelView, Standing, StandingMsg};
use shared::protocol::people::WorkOrder as Order;
use shared::territory::{Climb, Rank, TERRITORY, conditions, hours_a_week};
use shared::{ActionStatusEnum, ActionTypeEnum, BuildingTypeEnum, OrganizationType, ProfessionEnum};
use sqlx::PgConnection;

use crate::action_processor::{ActionInfo, ActionProcessor};
use crate::database::tables::{Held, Place, Worker, feel, hold, load_workers, parcels_of, save_keep, save_steps};
use crate::networking::server::bridge::BridgeEvent;
use crate::work::failed;
use crate::world::territory::parcels::Parcels;

/// Those who go on guard by themselves. Anyone else may be sent.
const GUARDS: [ProfessionEnum; 2] = [ProfessionEnum::Warrior, ProfessionEnum::Scout];
const DAY: f64 = 86400.0;

/// The rank of a domain as the database has it.
struct Ranked {
    people: u32,
    climb: Climb,
}

impl ActionProcessor {
    /// How long a day of the game lasts, in real seconds.
    pub(crate) fn day(&self) -> f64 {
        DAY / self.dev_config.speed_factor() as f64
    }

    pub(crate) fn week(&self) -> f64 {
        7.0 * self.day()
    }

    /// The rank that a lord builds with.
    pub(crate) async fn rank_of(&self, db: &mut PgConnection, lord: u64) -> Result<Rank, String> {
        let kind: Option<i16> = sqlx::query_scalar(
            "SELECT organization_type_id FROM organizations.organizations
             WHERE leader_unit_id = $1 AND organization_type_id BETWEEN 1 AND 19 ORDER BY id LIMIT 1",
        )
        .bind(lord as i64)
        .fetch_optional(db)
        .await
        .map_err(failed)?;
        Ok(kind.map_or(Rank::Hamlet, |kind| Rank::of(OrganizationType::from_id(kind))))
    }

    // ---------- What the player knows ----------

    /// Tells a player their rank and the state of their land, if something has changed.
    pub async fn show_standing(&self, player_id: u64, always: bool) {
        match self.standing_of(player_id).await {
            Ok(standing) => {
                let mut told = self.standings.lock().await;
                if always || told.get(&player_id) != Some(&standing) {
                    told.insert(player_id, standing.clone());
                    self.bridge_sender.send(BridgeEvent::SendStanding { player_id, standing });
                }
            }
            Err(e) => tracing::error!("Standing of player {player_id} not sent: {e}"),
        }
    }

    async fn standing_of(&self, player_id: u64) -> Result<StandingMsg, String> {
        let mut db = self.db_tables.pool.begin().await.map_err(failed)?;
        let Some((domain, _)) = self.domain_led_by(&mut db, player_id).await? else { return Ok(StandingMsg(None)) };
        let Ranked { people, climb } = self.ranked(&mut db, domain).await?;
        let built = built(&mut db, domain).await.map_err(failed)?;
        let held = parcels_of(&mut db, domain).await.map_err(failed)?;
        drop(db);
        let land = self.land(domain).await?;
        let (parcels, now, day) = (Parcels::read(&self.db_tables.pool).await?, now(), self.day());
        let view = |mut one: Held| {
            one.pass(now, self.week());
            let ours = parcels.cells_of(one.seed).into_iter().filter(|cell| land.contains(cell));
            ParcelView {
                cell: ours.min_by_key(|cell| (hex_distance(*cell, one.seed), cell.q, cell.r)).unwrap_or(one.seed),
                home: one.home,
                condition: one.keep.condition.round() as u8,
                hours: hours_a_week(one.steps),
                kept_until: one.keep.until,
                contestable: one.is_contestable(),
            }
        };
        Ok(StandingMsg(Some(Standing {
            rank: climb.rank,
            conditions: climb.rank.next().map_or(Vec::new(), |next| conditions(next, people, &built)),
            rises_at: climb.rises_at(day),
            falls_at: climb.falls_at(day),
            parcels: held.into_iter().map(view).collect(),
        })))
    }

    // ---------- The rank ----------

    async fn ranked(&self, db: &mut PgConnection, domain: u64) -> Result<Ranked, String> {
        let (people, kind, ready_since, short_since): (i32, i16, Option<f64>, Option<f64>) = sqlx::query_as(
            "SELECT population, organization_type_id, extract(epoch FROM rank_ready_since)::float8,
                    extract(epoch FROM rank_short_since)::float8
             FROM organizations.organizations WHERE id = $1 FOR UPDATE",
        )
        .bind(domain as i64)
        .fetch_one(db)
        .await
        .map_err(failed)?;
        let rank = Rank::of(OrganizationType::from_id(kind));
        Ok(Ranked { people: people.max(0) as u32, climb: Climb { rank, ready_since, short_since } })
    }

    /// The domain rises or falls when its time has come.
    pub async fn see_rank(&self, domain: u64, lord: u64) {
        match self.try_see_rank(domain).await {
            Ok(None) => {}
            Ok(Some((before, after))) => {
                tracing::info!("Domain {domain} goes from {before:?} to {after:?}");
                if let Ok(Some(player_id)) = self.db_tables.units.load_unit(lord).await.map(|lord| lord.player_id) {
                    let name = |rank: Rank| rank.name().to_lowercase();
                    let reason = if after > before {
                        format!("Votre domaine a grandi : {} hier, {} aujourd'hui", name(before), name(after))
                    } else {
                        format!("Trop de gens sont partis : votre domaine redevient {}. Rien n'est détruit", name(after))
                    };
                    self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
                }
            }
            Err(e) => tracing::error!("Rank of domain {domain}: {e}"),
        }
    }

    async fn try_see_rank(&self, domain: u64) -> Result<Option<(Rank, Rank)>, String> {
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        let Ranked { people, mut climb } = self.ranked(&mut tx, domain).await?;
        let before = climb;
        // A barony and what is above do not come from the land alone.
        if before.rank.organization().to_id() != self.kind_of(&mut tx, domain).await? {
            return Ok(None);
        }
        climb.pass(now(), self.day(), people, &built(&mut tx, domain).await.map_err(failed)?);
        if climb == before {
            return Ok(None);
        }
        sqlx::query(
            "UPDATE organizations.organizations SET organization_type_id = $2, rank_ready_since = to_timestamp($3),
                 rank_short_since = to_timestamp($4) WHERE id = $1",
        )
        .bind(domain as i64)
        .bind(climb.rank.organization().to_id())
        .bind(climb.ready_since)
        .bind(climb.short_since)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
        tx.commit().await.map_err(failed)?;
        Ok((climb.rank != before.rank).then_some((before.rank, climb.rank)))
    }

    async fn kind_of(&self, db: &mut PgConnection, domain: u64) -> Result<i16, String> {
        sqlx::query_scalar("SELECT organization_type_id FROM organizations.organizations WHERE id = $1")
            .bind(domain as i64)
            .fetch_one(db)
            .await
            .map_err(failed)
    }

    // ---------- The guard ----------

    /// The hours of a round for the parcel that needs it most, where nobody else is going. Nothing
    /// when all the land is kept.
    pub(crate) async fn next_guard(&self, player_id: u64, people: &[u64]) -> Result<Option<f64>, String> {
        let mut db = self.db_tables.pool.begin().await.map_err(failed)?;
        let Some((domain, _)) = self.domain_led_by(&mut db, player_id).await? else { return Ok(None) };
        let due = self.due(&mut db, domain).await?;
        let others = |info: &&ActionInfo| {
            info.player_id == player_id
                && info.action_type == ActionTypeEnum::Guard
                && info.is_active()
                && info.unit_ids.iter().any(|id| !people.contains(id))
        };
        let under_way = self.active_actions.read().await.values().filter(others).count();
        let hours = |one: &Held| hours_a_week(one.steps).min(TERRITORY.expansion.hours_a_day);
        Ok(due.get(under_way).map(hours))
    }

    /// The parcels to guard again, the one left for the longest time first.
    async fn due(&self, db: &mut PgConnection, domain: u64) -> Result<Vec<Held>, String> {
        let (now, week) = (now(), self.week());
        let mut held = parcels_of(db, domain).await.map_err(failed)?;
        held.retain(|one| one.keep.is_due(now, week, one.steps));
        held.sort_by(|a, b| a.keep.until.total_cmp(&b.keep.until));
        Ok(held)
    }

    /// The round is over: its hours count for the parcel that needs them most.
    pub(crate) async fn finish_guard(&self, info: &ActionInfo) -> Result<(), String> {
        let lord = self.find_lord_unit_id(info.player_id).await?.ok_or("Aucun seigneur trouvé")?;
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        hold(&mut tx, &[Place::Person(lord)]).await.map_err(failed)?;
        feel(&mut tx, &info.unit_ids, self.dev_config.speed_factor()).await.map_err(failed)?;
        let hours: f64 = sqlx::query_scalar(
            "UPDATE actions.scheduled_actions SET status_id = $2 WHERE id = $1 RETURNING work_hours",
        )
        .bind(info.action_id as i64)
        .bind(ActionStatusEnum::Completed.to_id())
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
        let workers = load_workers(&mut tx, &self.game_state.people, &info.unit_ids).await.map_err(failed)?;
        let hours = hours * workers.iter().map(Worker::pace).sum::<f64>();
        if let Some((domain, _)) = self.domain_led_by(&mut tx, info.player_id).await?
            && let Some(parcel) = self.due(&mut tx, domain).await?.first_mut()
        {
            parcel.keep.guard(now(), self.week(), hours, parcel.steps);
            save_keep(&mut tx, parcel).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        self.show_standing(info.player_id, false).await;
        Ok(())
    }

    /// Warriors and scouts who have nothing to do see to the land.
    pub async fn keep_land(&self, domain: u64, lord: u64) {
        if let Err(e) = self.try_keep_land(domain, lord).await {
            tracing::error!("Guard of domain {domain}: {e}");
        }
    }

    async fn try_keep_land(&self, domain: u64, lord: u64) -> Result<(), String> {
        let Some(player_id) = self.db_tables.units.load_unit(lord).await?.player_id else { return Ok(()) };
        for (id, post) in self.idle(domain, player_id, &GUARDS.map(ProfessionEnum::to_id)).await? {
            if self.next_guard(player_id, &[id]).await?.is_none() {
                break;
            }
            self.set_to_work(post, Order::Guard, id).await?;
        }
        self.show_standing(player_id, false).await;
        Ok(())
    }
}

/// What stands in a domain and is open.
async fn built(db: &mut PgConnection, domain: u64) -> Result<HashSet<BuildingTypeEnum>, sqlx::Error> {
    let kinds: Vec<i32> = sqlx::query_scalar(
        "SELECT DISTINCT b.building_type_id FROM buildings.buildings_base b
         JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
         WHERE t.organization_id = $1 AND b.is_built AND b.condition >= 1",
    )
    .bind(domain as i64)
    .fetch_all(db)
    .await?;
    Ok(kinds.into_iter().filter_map(|id| BuildingTypeEnum::from_id(id as i16)).collect())
}

/// Counts again how far each parcel of a domain is from its first one. Those that nothing links to
/// it any more keep what they had.
pub(crate) async fn measure_steps(db: &mut PgConnection, parcels: &Parcels, domain: u64) -> Result<(), sqlx::Error> {
    let held = parcels_of(db, domain).await?;
    let mut steps: HashMap<GridCell, i32> = held.iter().filter(|one| one.home).map(|one| (one.seed, 0)).collect();
    let mut left: VecDeque<GridCell> = steps.keys().copied().collect();
    while let Some(seed) = left.pop_front() {
        let beside: HashSet<GridCell> =
            parcels.cells_of(seed).iter().flat_map(|cell| cell.neighbors()).map(|cell| parcels.parcel_of(cell)).collect();
        for one in held.iter().filter(|one| beside.contains(&one.seed)) {
            if !steps.contains_key(&one.seed) {
                steps.insert(one.seed, steps[&seed] + 1);
                left.push_back(one.seed);
            }
        }
    }
    for one in held {
        if let Some(steps) = steps.get(&one.seed).filter(|steps| **steps != one.steps) {
            save_steps(db, one.seed, *steps).await?;
        }
    }
    Ok(())
}

pub(crate) fn now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}
