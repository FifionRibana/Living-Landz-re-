//! The teams that mark out a new parcel, post after post. The client is told of each post once it
//! is set, and of the land once it is theirs: see `shared::protocol::survey`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use shared::grid::GridCell;
use shared::people::Need;
use shared::people::settings::ADULT_AGE;
use shared::protocol::survey::{ExpansionMsg, Report, SurveyMsg, TeamView};
use shared::territory::{Soil, Stage, TERRITORY, guess, hours, is_dwelling, is_water, needs, rations, rations_back};
use shared::{BiomeTypeEnum, BuildingTypeEnum, SlotPosition, SlotType, TerrainChunkId};
use sqlx::PgConnection;

use crate::action_processor::ActionProcessor;
use crate::database::tables::{
    Held, Member, Place, Survey, Worker, close_survey, due_surveys, hold, hold_up_survey, load_workers, lose_parcel,
    move_team, open_survey, parcels_at, practise, save_step, standing_at, start_survey, survey_members, unread_report,
};
use crate::networking::server::bridge::BridgeEvent;
use crate::population::{close_stores, open_stores};
use crate::standing::{measure_steps, now};
use crate::work::failed;
use crate::world::components::tree_density;
use crate::world::territory::border::draw_border;
use crate::world::territory::parcels::Parcels;
use crate::world::territory::walk::posts;

const SURVEYING: &str = "surveying";
/// From this density, a cell is a wood.
const WOOD: f32 = 0.5;
/// How many trees a surveyor tells of.
const TREES_TOLD: usize = 2;

/// Looks each second for the posts to set. Those that should have been while the server was
/// stopped are set at once.
pub fn start_surveys(people: Arc<ActionProcessor>) {
    tokio::spawn(async move {
        let mut clock = tokio::time::interval(Duration::from_secs(1));
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            clock.tick().await;
            people.advance_surveys().await;
        }
    });
}

/// A parcel as the server sees it.
struct Target {
    cells: Vec<GridCell>,
    ours: HashSet<GridCell>,
    /// Those of other domains.
    taken: HashSet<GridCell>,
    /// Who has the parcel, or some of it.
    holder: Option<(i64, String)>,
    /// Someone else has it, or all that it is made of.
    gone: bool,
    /// The domain that no longer guards it, and would lose it.
    weak: Option<i64>,
}

impl Target {
    fn free(&self) -> Vec<GridCell> {
        self.cells.iter().filter(|cell| !self.ours.contains(cell) && !self.taken.contains(cell)).copied().collect()
    }

    fn posts(&self) -> Vec<GridCell> {
        posts(&self.cells, &self.ours, |cell| self.taken.contains(cell))
    }

    /// Where a team sees that it is another's.
    fn threshold(&self) -> Option<GridCell> {
        let beside = |cell: &&GridCell| cell.neighbors().iter().any(|next| self.ours.contains(next));
        self.cells.iter().filter(beside).min_by_key(|cell| (cell.q, cell.r)).copied()
    }
}

/// What happened to a team, told once the database has it.
enum Step {
    Waits,
    Post(GridCell),
    Over { back: Vec<(u64, String, i32)>, report: Report, loser: Option<i64> },
}

impl ActionProcessor {
    pub async fn survey(&self, player_id: u64, asked: SurveyMsg) {
        let done = match asked {
            SurveyMsg::Look => Ok(()),
            SurveyMsg::Leave { side, surveyor, helpers } => {
                self.send_team(player_id, side, surveyor, helpers).await.map_err(|why| format!("L'équipe ne part pas. {why}"))
            }
            SurveyMsg::Recall => self.recall_team(player_id).await.map_err(|why| format!("L'équipe ne revient pas. {why}")),
            SurveyMsg::Read => self.forget_report(player_id).await,
        };
        if let Err(reason) = done {
            self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        }
        self.show_expansion(player_id).await;
    }

    pub async fn show_expansion(&self, player_id: u64) {
        match self.expansion_of(player_id).await {
            Ok(expansion) => self.bridge_sender.send(BridgeEvent::SendExpansion { player_id, expansion }),
            Err(e) => tracing::error!("Expansion of player {player_id} not sent: {e}"),
        }
    }

    pub(crate) async fn domain_led_by(&self, db: &mut PgConnection, player_id: u64) -> Result<Option<(u64, u64)>, String> {
        let found: Option<(i64, i64)> = sqlx::query_as(
            "SELECT o.id, u.id FROM organizations.organizations o JOIN units.units u ON u.id = o.leader_unit_id
             WHERE u.player_id = $1 AND u.is_lord LIMIT 1",
        )
        .bind(player_id as i64)
        .fetch_optional(db)
        .await
        .map_err(failed)?;
        Ok(found.map(|(domain, lord)| (domain as u64, lord as u64)))
    }

    pub async fn expansion_of(&self, player_id: u64) -> Result<ExpansionMsg, String> {
        // The team does not move meanwhile.
        let mut db = self.db_tables.pool.begin().await.map_err(failed)?;
        let Some((domain, _)) = self.domain_led_by(&mut db, player_id).await? else { return Ok(ExpansionMsg::default()) };
        let mut told = ExpansionMsg {
            stage: Some(self.stage(&mut db, domain).await?),
            report: unread_report(&mut db, domain).await.map_err(failed)?,
            ..Default::default()
        };
        let Some(survey) = open_survey(&mut db, domain).await.map_err(failed)? else {
            let ours = self.land(domain).await?;
            let sides = self.sides(&ours).await?;
            let seeds: Vec<GridCell> = sides.keys().copied().collect();
            let held = parcels_at(&mut db, &seeds).await.map_err(failed)?;
            let weak = held.iter().filter(|one| self.is_weak(one)).map(|one| sides[&one.seed]);
            let in_order = |cells: &mut Vec<GridCell>| {
                cells.sort_by_key(|cell| (cell.q, cell.r));
                cells.dedup();
            };
            told.weak = weak.collect();
            told.sides = sides.into_values().collect();
            in_order(&mut told.weak);
            in_order(&mut told.sides);
            return Ok(told);
        };
        let members = survey_members(&mut db, survey.id).await.map_err(failed)?;
        let Some(first) = members.first() else { return Ok(told) };
        let workers = self.team(&mut db, &members).await?;
        let level = self.surveyor(&survey, &workers).map_or(0.0, |(_, level)| level);
        let set = if survey.posts == 0 { Vec::new() } else { self.target(&mut db, domain, survey.seed).await?.posts() };
        told.team = Some(TeamView {
            surveyor: survey.surveyor,
            people: members.iter().map(|member| member.id).collect(),
            cell: first.cell,
            posts: set.into_iter().take(survey.posts).collect(),
            back: guess(level, members.len() - 1)
                .map(|days| survey.started_at + days * 86400.0 / self.dev_config.speed_factor() as f64),
            food: survey.food,
        });
        Ok(told)
    }

    /// What the domain has, and what it needs for one more parcel. The days of a domain from before
    /// the parcels are those since it was founded.
    async fn stage(&self, db: &mut PgConnection, domain: u64) -> Result<(Stage, Stage), String> {
        let (population, parcels, days): (i32, i64, f64) = sqlx::query_as(
            "SELECT o.population, count(p.seed_q),
                    (extract(epoch FROM now() - coalesce(max(CASE WHEN p.home THEN least(p.claimed_at, o.created_at)
                                                                  ELSE p.claimed_at END), o.created_at)) / 86400)::float8
             FROM organizations.organizations o LEFT JOIN organizations.parcels p ON p.organization_id = o.id
             WHERE o.id = $1 GROUP BY o.id",
        )
        .bind(domain as i64)
        .fetch_one(&mut *db)
        .await
        .map_err(failed)?;
        let built: Vec<i32> = sqlx::query_scalar(
            "SELECT b.building_type_id FROM buildings.buildings_base b
             JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
             WHERE t.organization_id = $1 AND b.is_built",
        )
        .bind(domain as i64)
        .fetch_all(db)
        .await
        .map_err(failed)?;
        let dwellings = built.into_iter().filter_map(|id| BuildingTypeEnum::from_id(id as i16));
        let has = Stage {
            people: population.into(),
            dwellings: dwellings.filter(|kind| is_dwelling(*kind)).count() as f64,
            days: (days * self.dev_config.speed_factor() as f64).floor(),
        };
        Ok((has, if self.dev_config.survey { Stage::default() } else { needs(parcels as usize) }))
    }

    pub(crate) async fn land(&self, domain: u64) -> Result<HashSet<GridCell>, String> {
        Ok(self.db_tables.organizations.load_territory_cells(domain).await?.into_iter().collect())
    }

    /// Where a team can go, and the parcel each way leads to. Nothing waits beyond the map.
    async fn sides(&self, ours: &HashSet<GridCell>) -> Result<HashMap<GridCell, GridCell>, String> {
        let parcels = Parcels::read(&self.db_tables.pool).await?;
        let mut sides = parcels.sides(ours);
        sides.retain(|seed, _| parcels.cells_of(*seed).iter().any(|cell| self.biome_far(*cell).is_some()));
        Ok(sides)
    }

    /// Whether another domain may take it.
    fn is_weak(&self, parcel: &Held) -> bool {
        let mut parcel = parcel.clone();
        parcel.pass(now(), self.week());
        parcel.is_contestable()
    }

    async fn target(&self, db: &mut PgConnection, domain: u64, seed: GridCell) -> Result<Target, String> {
        let mut cells = Parcels::read(&self.db_tables.pool).await?.cells_of(seed);
        cells.retain(|cell| self.biome_far(*cell).is_some());
        let (q, r): (Vec<i32>, Vec<i32>) = cells.iter().map(|cell| (cell.q, cell.r)).unzip();
        let holder: Option<(i64, String)> = sqlx::query_as(
            "SELECT o.id, o.name FROM organizations.parcels p JOIN organizations.organizations o ON o.id = p.organization_id
             WHERE p.seed_q = $1 AND p.seed_r = $2 AND o.id <> $3",
        )
        .bind(seed.q)
        .bind(seed.r)
        .bind(domain as i64)
        .fetch_optional(&mut *db)
        .await
        .map_err(failed)?;
        let others: Vec<(i32, i32, i64, String)> = sqlx::query_as(
            "SELECT t.cell_q, t.cell_r, o.id, o.name FROM organizations.territory_cells t
             JOIN organizations.organizations o ON o.id = t.organization_id
             WHERE o.id <> $3 AND (t.cell_q, t.cell_r) IN (SELECT * FROM unnest($1::int[], $2::int[]))
             ORDER BY o.id, t.cell_q, t.cell_r",
        )
        .bind(q)
        .bind(r)
        .bind(domain as i64)
        .fetch_all(&mut *db)
        .await
        .map_err(failed)?;
        let held = parcels_at(&mut *db, &[seed]).await.map_err(failed)?;
        let weak = held.iter().find(|one| one.domain != domain as i64 && self.is_weak(one)).map(|one| one.domain);
        let kept = others.iter().filter(|(_, _, id, _)| Some(*id) != weak);
        let taken = kept.map(|(q, r, ..)| GridCell { q: *q, r: *r }).collect();
        let gone = holder.is_some() && weak.is_none();
        let holder = holder.or_else(|| others.into_iter().next().map(|(_, _, id, name)| (id, name)));
        let mut target = Target { cells, ours: self.land(domain).await?, taken, holder, gone, weak };
        target.gone |= target.free().is_empty();
        Ok(target)
    }

    async fn team(&self, db: &mut PgConnection, members: &[Member]) -> Result<Vec<Worker>, String> {
        let ids: Vec<u64> = members.iter().map(|member| member.id).collect();
        load_workers(db, &self.game_state.people, &ids).await.map_err(failed)
    }

    /// How much someone knows of it.
    fn level(&self, worker: &Worker) -> f64 {
        self.game_state.people.by_slug(SURVEYING).map_or(0.0, |skill| worker.knowledge(skill))
    }

    /// The one who was chosen, or the best of those who can still walk.
    fn surveyor<'a>(&self, survey: &Survey, team: &'a [Worker]) -> Option<(&'a Worker, f64)> {
        let able = team.iter().filter(|one| one.pace() > 0.0).map(|one| (one, self.level(one)));
        able.max_by(|a, b| {
            let chosen = |one: &Worker| Some(one.id) == survey.surveyor;
            chosen(a.0).cmp(&chosen(b.0)).then(a.1.total_cmp(&b.1))
        })
    }

    /// What they walk through there. The map knows nothing of rocks.
    async fn soil(&self, db: &mut PgConnection, cell: GridCell) -> Result<Soil, String> {
        let known: Option<(i16, Option<f32>, bool)> = sqlx::query_as(
            "SELECT c.biome_id, c.tree_density,
                    EXISTS (SELECT FROM farming.fields f WHERE f.cell_q = c.q AND f.cell_r = c.r)
             FROM terrain.cells c WHERE c.q = $1 AND c.r = $2",
        )
        .bind(cell.q)
        .bind(cell.r)
        .fetch_optional(db)
        .await
        .map_err(failed)?;
        let (biome, trees, field) = match known {
            Some((biome, trees, field)) => {
                (BiomeTypeEnum::from_id(biome).unwrap_or(BiomeTypeEnum::Undefined), trees.unwrap_or(0.0), field)
            }
            None => {
                let biome = self.biome_far(cell).unwrap_or(BiomeTypeEnum::Undefined);
                (biome, tree_density(biome), false)
            }
        };
        Ok(match biome {
            BiomeTypeEnum::River => Soil::River,
            biome if is_water(biome) => Soil::Sea,
            _ if field => Soil::Field,
            _ if trees >= WOOD => Soil::Forest,
            _ => Soil::Plain,
        })
    }

    /// The one of a cell that nobody has seen yet. Nothing out of the map.
    fn biome_far(&self, cell: GridCell) -> Option<BiomeTypeEnum> {
        self.world.biome_at(self.grid_config.layout.hex_to_world_pos(cell.to_hex()))
    }

    /// Real seconds for some hours of work.
    fn lasts(&self, hours: f64) -> f64 {
        hours / TERRITORY.expansion.hours_a_day * 86400.0 / self.dev_config.speed_factor() as f64
    }

    /// Until the first post, or until they see that the land is another's.
    async fn first_post(&self, db: &mut PgConnection, target: &Target, level: f64, helpers: usize) -> Result<f64, String> {
        let first = if target.gone { target.threshold() } else { target.posts().first().copied() };
        let way = match first {
            Some(cell) => hours(self.soil(db, cell).await?, level, helpers),
            None => 0.0,
        };
        Ok(self.lasts(TERRITORY.expansion.start_hours + way))
    }

    // ---------- Leaving, and coming back ----------

    async fn send_team(&self, player_id: u64, side: GridCell, surveyor: u64, helpers: Vec<u64>) -> Result<(), String> {
        let helpers: HashSet<u64> = helpers.into_iter().filter(|id| *id != surveyor).collect();
        if helpers.len() > TERRITORY.expansion.helpers_max {
            return Err(format!("{} aides au plus", TERRITORY.expansion.helpers_max));
        }
        let mut people = vec![surveyor];
        people.extend(&helpers);

        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        let (domain, lord) = self.domain_led_by(&mut tx, player_id).await?.ok_or("Vous n'avez pas encore de domaine")?;
        hold(&mut tx, &[Place::Person(lord)]).await.map_err(failed)?;
        if open_survey(&mut tx, domain).await.map_err(failed)?.is_some() {
            return Err("Une équipe borne déjà une terre".into());
        }
        let (has, needed) = self.stage(&mut tx, domain).await?;
        if let Some(lacks) = has.lacks(&needed) {
            return Err(lacks);
        }

        let ids: Vec<i64> = people.iter().map(|id| *id as i64).collect();
        let members: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM organizations.members WHERE organization_id = $1 AND unit_id = ANY($2) AND unit_id <> $3",
        )
        .bind(domain as i64)
        .bind(&ids)
        .bind(lord as i64)
        .fetch_one(&mut *tx)
        .await
        .map_err(failed)?;
        if members as usize != people.len() {
            return Err("Seuls les gens du domaine peuvent borner une terre".into());
        }
        self.check_here(&people).await?;
        let before = standing_at(&mut tx, &people).await.map_err(failed)?;
        let team = load_workers(&mut tx, &self.game_state.people, &people).await.map_err(failed)?;
        for one in &team {
            if one.age < ADULT_AGE {
                return Err(format!("{} est trop jeune", one.name));
            }
            if one.pace() <= 0.0 {
                return Err(format!("{} est au lit", one.name));
            }
            if !before.contains_key(&one.id) {
                return Err(format!("{} est en chemin", one.name));
            }
        }
        let chief = team.iter().find(|one| one.id == surveyor).ok_or("Il faut un arpenteur")?;
        let level = self.level(chief);

        let ours = self.land(domain).await?;
        let sides = self.sides(&ours).await?;
        let mut seeds: Vec<GridCell> = sides.into_iter().filter(|(_, cell)| *cell == side).map(|(seed, _)| seed).collect();
        seeds.sort_by_key(|seed| (seed.q, seed.r));
        // Two parcels can share the same side: the one that is free, then.
        let mut target = None;
        for seed in seeds {
            let found = self.target(&mut tx, domain, seed).await?;
            if target.is_none() || !found.gone {
                let free = !found.gone;
                target = Some((seed, found));
                if free {
                    break;
                }
            }
        }
        let (seed, target) = target.ok_or("Votre domaine ne s'arrête pas là")?;

        let packed = rations(level, helpers.len());
        if !self.dev_config.skip_resource_check() {
            let mut stores = open_stores(&mut tx, &self.game_state.people, domain as i64, lord).await.map_err(failed)?;
            let (got, _) = stores.take(&self.game_state.people, Need::Food, packed);
            if got + 0.01 < packed {
                return Err(format!("Il faut {packed} rations, et il n'y en a que {}", got.floor()));
            }
            close_stores(&mut tx, &self.game_state.people, domain as i64, lord, &stores).await.map_err(failed)?;
        }
        let first_in = self.first_post(&mut tx, &target, level, helpers.len()).await?;
        let id = start_survey(&mut tx, domain, seed, surveyor, &people, packed, first_in).await.map_err(failed)?;
        let members = survey_members(&mut tx, id).await.map_err(failed)?;
        move_team(&mut tx, id, side, self.chunk_of(side)).await.map_err(failed)?;
        tx.commit().await.map_err(failed)?;

        tracing::info!("Domain {domain} sends {} people to mark out a parcel", people.len());
        // Nobody can give them a new work any more.
        self.leave_work(&people).await;
        self.tell_moves(player_id, &members, |_| side);
        self.show_stock(player_id, lord).await;
        Ok(())
    }

    async fn recall_team(&self, player_id: u64) -> Result<(), String> {
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        let (domain, lord) = self.domain_led_by(&mut tx, player_id).await?.ok_or("Vous n'avez pas encore de domaine")?;
        hold(&mut tx, &[Place::Person(lord)]).await.map_err(failed)?;
        let survey = open_survey(&mut tx, domain).await.map_err(failed)?.ok_or("Personne n'est parti")?;
        let members = survey_members(&mut tx, survey.id).await.map_err(failed)?;
        let ids: Vec<u64> = members.iter().map(|member| member.id).collect();
        self.check_no_fight(&ids).await?;
        let back = self.finish(&mut tx, &survey, &Report::Recalled).await?;
        tx.commit().await.map_err(failed)?;
        self.tell_back(&survey, &members, back).await;
        Ok(())
    }

    async fn forget_report(&self, player_id: u64) -> Result<(), String> {
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let Some((domain, _)) = self.domain_led_by(&mut db, player_id).await? else { return Ok(()) };
        sqlx::query("UPDATE organizations.surveys SET report = NULL WHERE organization_id = $1 AND report IS NOT NULL")
            .bind(domain as i64)
            .execute(&mut *db)
            .await
            .map_err(failed)?;
        Ok(())
    }

    fn chunk_of(&self, cell: GridCell) -> TerrainChunkId {
        cell.to_chunk_id(&self.grid_config.layout)
    }

    fn tell_moves(&self, player_id: u64, members: &[Member], to: impl Fn(&Member) -> GridCell) {
        for member in members {
            let to_cell = to(member);
            self.bridge_sender.send(BridgeEvent::SendUnitPositionUpdated {
                player_id,
                unit_id: member.id,
                from_cell: member.cell,
                from_chunk: member.chunk,
                to_cell,
                to_chunk: self.chunk_of(to_cell),
            });
        }
    }

    // ---------- On the way ----------

    /// The team of these people waits before its next post. Gives whether there is one.
    pub async fn delay_survey(&self, people: &[u64], until: u64) -> bool {
        hold_up_survey(&self.db_tables.pool, people, until).await.unwrap_or_else(|e| {
            tracing::error!("The team of {people:?} does not wait: {e}");
            false
        })
    }

    /// Every team sets the posts that it should have by now.
    pub async fn advance_surveys(&self) {
        let due = match due_surveys(&self.db_tables.pool).await {
            Ok(due) => due,
            Err(e) => return tracing::error!("No team advances: {e}"),
        };
        for (domain, lord) in due {
            while match self.advance(domain, lord).await {
                Ok(again) => again,
                Err(e) => {
                    tracing::error!("The team of domain {domain} does not advance: {e}");
                    false
                }
            } {}
        }
    }

    /// One more post, if its time has come. Gives whether there may be another one.
    async fn advance(&self, domain: u64, lord: u64) -> Result<bool, String> {
        let mut tx = self.db_tables.pool.begin().await.map_err(failed)?;
        hold(&mut tx, &[Place::Person(lord)]).await.map_err(failed)?;
        let Some(survey) = open_survey(&mut tx, domain).await.map_err(failed)? else { return Ok(false) };
        let now: f64 = sqlx::query_scalar("SELECT extract(epoch FROM clock_timestamp())::float8")
            .fetch_one(&mut *tx)
            .await
            .map_err(failed)?;
        if survey.next_at > now {
            return Ok(false);
        }
        let members = survey_members(&mut tx, survey.id).await.map_err(failed)?;
        let step = self.step(&mut tx, &survey, &members).await?;
        tx.commit().await.map_err(failed)?;
        match step {
            Step::Waits => return Ok(false),
            Step::Post(cell) => self.tell_moves(survey.player, &members, |_| cell),
            Step::Over { back, report, loser } => {
                self.tell_back(&survey, &members, back).await;
                if let Err(e) = self.tell_land(&survey, &report).await {
                    tracing::error!("The end of the survey of domain {domain} is not told: {e}");
                }
                if let Some(loser) = loser
                    && let Err(e) = self.tell_loss(&survey, loser).await
                {
                    tracing::error!("Domain {loser} is not told that it lost a parcel: {e}");
                }
                self.show_standing(survey.player, false).await;
            }
        }
        self.show_expansion(survey.player).await;
        Ok(true)
    }

    async fn step(&self, db: &mut PgConnection, survey: &Survey, members: &[Member]) -> Result<Step, String> {
        let ids: Vec<u64> = members.iter().map(|member| member.id).collect();
        if self.check_no_fight(&ids).await.is_err() {
            return Ok(Step::Waits);
        }
        let mut team = self.team(db, members).await?;
        let Some((chief, level)) = self.surveyor(survey, &team) else {
            return self.over(db, survey, Report::Lost).await;
        };
        let chief = chief.id;
        let helpers = team.iter().filter(|one| one.pace() > 0.0).count() - 1;
        let target = self.target(db, survey.domain, survey.seed).await?;
        let here = members.first().map_or(survey.seed, |member| member.cell);
        if target.gone {
            let at = if survey.posts == 0 { target.threshold().unwrap_or(here) } else { here };
            let by = target.holder.map(|(_, name)| name);
            return self.over(db, survey, Report::Taken { by, at }).await;
        }
        let walk = target.posts();
        if let Some(post) = walk.get(survey.posts) {
            move_team(db, survey.id, *post, self.chunk_of(*post)).await.map_err(failed)?;
            let skill = self.game_state.people.by_slug(SURVEYING);
            if let (Some(skill), Some(chief)) = (skill, team.iter_mut().find(|one| one.id == chief)) {
                let hours = hours(self.soil(db, *post).await?, level, helpers);
                practise(db, &self.game_state.people, chief, skill, hours, None).await.map_err(failed)?;
            }
        }
        let set = (survey.posts + 1).min(walk.len());
        if let Some(next) = walk.get(set) {
            let way = self.lasts(hours(self.soil(db, *next).await?, level, helpers));
            // From the time it was due, not from now: the server may have been stopped.
            save_step(db, survey.id, chief, set, survey.next_at + way).await.map_err(failed)?;
            return Ok(Step::Post(walk[set - 1]));
        }

        // The loop is closed.
        if !self.claim(db, survey, &target).await? {
            let holder = self.target(db, survey.domain, survey.seed).await?.holder;
            return self.over(db, survey, Report::Taken { by: holder.map(|(_, name)| name), at: here }).await;
        }
        let report = self.look_at(db, walk, &target.free(), level).await?;
        let back = self.finish(db, survey, &report).await?;
        Ok(Step::Over { back, report, loser: target.weak })
    }

    async fn over(&self, db: &mut PgConnection, survey: &Survey, report: Report) -> Result<Step, String> {
        let back = self.finish(db, survey, &report).await?;
        Ok(Step::Over { back, report, loser: None })
    }

    /// The free cells of the parcel are theirs, unless another domain was faster.
    async fn claim(&self, db: &mut PgConnection, survey: &Survey, target: &Target) -> Result<bool, String> {
        let parcels = Parcels::read(&self.db_tables.pool).await?;
        let beside: HashSet<GridCell> = target
            .cells
            .iter()
            .flat_map(|cell| cell.neighbors())
            .filter(|next| target.ours.contains(next))
            .map(|next| parcels.parcel_of(next))
            .collect();
        if let Some(loser) = target.weak {
            lose_parcel(db, loser, survey.seed, &target.cells).await.map_err(failed)?;
        }
        let (q, r): (Vec<i32>, Vec<i32>) = beside.iter().map(|seed| (seed.q, seed.r)).unzip();
        // The base refuses a parcel that has a master. One that an old domain starts from is theirs.
        let claimed = sqlx::query(
            "INSERT INTO organizations.parcels AS p (organization_id, seed_q, seed_r, steps)
             SELECT $1, $2, $3, coalesce(min(steps), 0) + 1 FROM organizations.parcels
             WHERE organization_id = $1 AND (seed_q, seed_r) IN (SELECT * FROM unnest($4::int[], $5::int[]))
             ON CONFLICT (seed_q, seed_r) DO UPDATE SET claimed_at = now() WHERE p.organization_id = $1",
        )
        .bind(survey.domain as i64)
        .bind(survey.seed.q)
        .bind(survey.seed.r)
        .bind(q)
        .bind(r)
        .execute(&mut *db)
        .await
        .map_err(failed)?;
        if claimed.rows_affected() == 0 {
            return Ok(false);
        }
        let (q, r): (Vec<i32>, Vec<i32>) = target.free().iter().map(|cell| (cell.q, cell.r)).unzip();
        sqlx::query(
            "INSERT INTO organizations.territory_cells (organization_id, cell_q, cell_r)
             SELECT $1, * FROM unnest($2::int[], $3::int[]) ON CONFLICT DO NOTHING",
        )
        .bind(survey.domain as i64)
        .bind(q)
        .bind(r)
        .execute(&mut *db)
        .await
        .map_err(failed)?;
        for domain in target.weak.into_iter().map(|id| id as u64).chain([survey.domain]) {
            measure_steps(db, &parcels, domain).await.map_err(failed)?;
        }
        Ok(true)
    }

    /// What the surveyor saw of it.
    async fn look_at(
        &self,
        db: &mut PgConnection,
        posts: Vec<GridCell>,
        land: &[GridCell],
        level: f64,
    ) -> Result<Report, String> {
        let (q, r): (Vec<i32>, Vec<i32>) = land.iter().map(|cell| (cell.q, cell.r)).unzip();
        let known: Vec<(i32, i32, i16, Option<f32>, Option<i16>)> = sqlx::query_as(
            "SELECT q, r, biome_id, tree_density, tree_type_id FROM terrain.cells
             WHERE (q, r) IN (SELECT * FROM unnest($1::int[], $2::int[]))",
        )
        .bind(q)
        .bind(r)
        .fetch_all(db)
        .await
        .map_err(failed)?;
        let known: HashMap<GridCell, _> =
            known.into_iter().map(|(q, r, biome, trees, kind)| (GridCell { q, r }, (biome, trees, kind))).collect();
        let (mut wood, mut water) = (0, 0);
        let mut kinds: HashMap<i16, u32> = HashMap::new();
        for cell in land {
            let (biome, density, kind) = match known.get(cell) {
                Some((biome, trees, kind)) => (BiomeTypeEnum::from_id(*biome), trees.unwrap_or(0.0), *kind),
                None => {
                    let biome = self.biome_far(*cell);
                    (biome, biome.map_or(0.0, tree_density), None)
                }
            };
            wood += u32::from(density >= WOOD);
            water += u32::from(biome.is_some_and(is_water));
            if let Some(kind) = kind {
                *kinds.entry(kind).or_default() += 1;
            }
        }
        let mut kinds: Vec<(i16, u32)> = kinds.into_iter().collect();
        kinds.sort_by_key(|(kind, count)| (u32::MAX - count, *kind));
        let trees = (level >= TERRITORY.expansion.clue_level)
            .then(|| kinds.into_iter().take(TREES_TOLD).map(|(kind, _)| kind).collect());
        Ok(Report::Done { posts, cells: land.len() as u32, wood, water, trees })
    }

    /// Everyone is home, with what is left of the food.
    async fn finish(
        &self,
        db: &mut PgConnection,
        survey: &Survey,
        report: &Report,
    ) -> Result<Vec<(u64, String, i32)>, String> {
        let back = match report {
            Report::Done { .. } => survey.food,
            _ => rations_back(survey.packed, survey.food),
        };
        let food = self.game_state.people.goods.iter().find(|good| good.need == Need::Food);
        let need = self.game_state.people.needs.iter().find(|rule| rule.need == Need::Food);
        if let (Some(food), Some(need)) = (food, need)
            && !self.dev_config.skip_resource_check()
        {
            sqlx::query(
                "INSERT INTO organizations.started_goods AS g (organization_id, need_id, food_group, parts)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (organization_id, need_id, food_group) DO UPDATE SET parts = g.parts + EXCLUDED.parts",
            )
            .bind(survey.domain as i64)
            .bind(need.id)
            .bind(&food.group)
            .bind(back)
            .execute(&mut *db)
            .await
            .map_err(failed)?;
        }
        close_survey(db, survey.id, report).await.map_err(failed)
    }

    async fn tell_back(&self, survey: &Survey, members: &[Member], places: Vec<(u64, String, i32)>) {
        self.tell_moves(survey.player, members, |member| member.from);
        for (unit_id, kind, index) in places {
            let Some(member) = members.iter().find(|member| member.id == unit_id) else { continue };
            let slot_type = if kind == "interior" { SlotType::Interior } else { SlotType::Exterior };
            let slot_position = Some(SlotPosition { slot_type, index: index as usize });
            self.bridge_sender.send(BridgeEvent::SendUnitSlotUpdated {
                player_id: survey.player,
                unit_id,
                cell: member.from,
                slot_position,
            });
        }
    }

    /// A domain learns that it lost a parcel: what stands there stays, in the land of another.
    async fn tell_loss(&self, survey: &Survey, loser: i64) -> Result<(), String> {
        let layout = &self.grid_config.layout;
        draw_border(&self.db_tables, layout, &self.bridge_sender, loser as u64).await?;
        let (player, taker): (Option<i64>, String) = sqlx::query_as(
            "SELECT u.player_id, (SELECT name FROM organizations.organizations WHERE id = $2)
             FROM organizations.organizations o JOIN units.units u ON u.id = o.leader_unit_id WHERE o.id = $1",
        )
        .bind(loser)
        .bind(survey.domain as i64)
        .fetch_one(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        let Some(player_id) = player.map(|id| id as u64) else { return Ok(()) };
        let reason = format!("{taker} a borné une de vos terres que personne ne gardait : elle est à eux");
        self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        self.show_domain(player_id).await;
        self.show_expansion(player_id).await;
        self.show_standing(player_id, false).await;
        Ok(())
    }

    /// Those who have to know whose land it is now, or that someone came.
    async fn tell_land(&self, survey: &Survey, report: &Report) -> Result<(), String> {
        match report {
            Report::Done { cells, .. } => {
                tracing::info!("Domain {} has one more parcel, of {cells} cells", survey.domain);
                let layout = &self.grid_config.layout;
                draw_border(&self.db_tables, layout, &self.bridge_sender, survey.domain).await?;
                self.show_domain(survey.player).await;
                self.show_land_taken(survey.seed).await;
            }
            Report::Taken { .. } => {
                let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
                let Some((holder, _)) = self.target(&mut db, survey.domain, survey.seed).await?.holder else {
                    return Ok(());
                };
                let player: Option<i64> = sqlx::query_scalar(
                    "SELECT u.player_id FROM organizations.organizations o JOIN units.units u ON u.id = o.leader_unit_id
                     WHERE o.id = $1 AND u.player_id IS NOT NULL",
                )
                .bind(holder)
                .fetch_optional(&mut *db)
                .await
                .map_err(failed)?;
                let name: String = sqlx::query_scalar("SELECT name FROM organizations.organizations WHERE id = $1")
                    .bind(survey.domain as i64)
                    .fetch_one(&mut *db)
                    .await
                    .map_err(failed)?;
                if let Some(player) = player {
                    let reason = format!("Des arpenteurs sont venus sur votre terre : ils sont de {name}");
                    self.bridge_sender.send(BridgeEvent::SendActionError { player_id: player as u64, reason });
                }
            }
            _ => {}
        }
        Ok(())
    }
}
