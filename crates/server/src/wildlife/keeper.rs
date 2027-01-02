//! Wakes the zones where people are, lets the herds walk, and writes them down.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use shared::GameState;
use shared::farming::{Climate, FARMING, FieldState, Plant, Stage, month, stage};
use shared::goods::day_of_year;
use shared::protocol::messages::{FlocksMsg, WildlifeMsg};
use shared::wildlife::{Eye, Flock, Ground, Meeting, Moment, Temper, Zone, is_wolf_moon};
use shared::{BuildingTypeEnum, grid::GridCell};
use sqlx::PgPool;
use tokio::sync::Mutex;

use super::{Deed, Pen, Wilds, grow_zone, open_zone, soil, zones_near};
use crate::fights::Fights;
use crate::database::tables::{
    Outsider, all_crops, all_folk, all_land, all_places, eat, eyes, load_flocks, load_herds, outsiders, save_raid, save_wildlife,
};
use crate::dev::DevConfig;
use crate::networking::server::bridge::{BridgeEvent, BridgeSender};
use crate::world::resources::WorldGlobalState;

/// Seconds between two looks at the people, and between two writings.
const LOOK: f64 = 60.0;
const WRITE: f64 = 600.0;
/// The same, for the people of the players who are here: they see from where they arrived.
const EYES: f64 = 5.0;

pub struct Keeper {
    pub pool: PgPool,
    pub world: Arc<WorldGlobalState>,
    pub game: Arc<GameState>,
    pub dev: Arc<DevConfig>,
    pub bridge: Arc<BridgeSender>,
    pub wilds: Arc<Mutex<Wilds>>,
    /// The players who are here.
    watched: Mutex<HashMap<u64, Watched>>,
}

#[derive(Default)]
struct Watched {
    /// Those of their people.
    eyes: Vec<Eye>,
    /// What they were told last.
    told: WildlifeMsg,
    flocks: FlocksMsg,
    /// When they came, as long as `DEV_ENCOUNTER` has nothing done for them.
    since: Option<Instant>,
}

impl Keeper {
    /// The herds as the last stop left them.
    pub async fn new(
        pool: PgPool,
        world: Arc<WorldGlobalState>,
        game: Arc<GameState>,
        dev: Arc<DevConfig>,
        bridge: Arc<BridgeSender>,
        wilds: Arc<Mutex<Wilds>>,
    ) -> Result<Self, sqlx::Error> {
        wilds.lock().await.load(load_herds(&pool, now()).await?);
        Ok(Self { pool, world, game, dev, bridge, wilds, watched: Mutex::default() })
    }

    pub fn moment(&self) -> Moment {
        Moment { hour: self.dev.hour(), month: month(day_of_year()), wolf_moon: self.dev.wolf_moon || is_wolf_moon(now()), now: now() }
    }

    fn speed(&self) -> f64 {
        self.dev.speed_factor() as f64
    }

    /// Looks where people are and what they built, wakes the zones around and lets the others
    /// sleep. Gives whether any did.
    pub async fn look(&self) -> Result<bool, sqlx::Error> {
        let folk = all_folk(&self.pool).await?;
        let land = all_land(&self.pool).await?;
        let (works, fences) = self.works().await?;
        let awake = zones_near(folk.iter().map(|folk| folk.cell).chain(land));
        let (outsiders, pens) = (outsiders(&self.pool).await?, self.pens().await?);

        let mut guard = self.wilds.lock().await;
        let wilds = &mut *guard;
        (wilds.folk, wilds.works, wilds.fences) = (folk, works, fences);
        (wilds.outsiders, wilds.pens) = (outsiders, pens);
        let species = &self.game.species;
        let new: Vec<Zone> = awake.iter().copied().filter(|zone| !wilds.zones.contains_key(zone)).collect();
        if new.is_empty() && wilds.zones.len() == awake.len() {
            return Ok(false);
        }
        wilds.learn(&awake, |zone| soil(&self.world, zone));
        let mut db = self.pool.acquire().await?;
        let mut opened = Vec::new();
        for zone in new {
            opened.push((zone, open_zone(&mut db, &self.world, species, zone, self.speed()).await?));
        }
        drop(db);
        let woken: Vec<Zone> = opened.iter().map(|(zone, _)| *zone).collect();
        wilds.zones.extend(opened);
        let asleep = wilds.sleep(species, &awake);
        for zone in &woken {
            wilds.settle(species, *zone, &self.moment(), self.speed(), true);
        }
        save_wildlife(&self.pool, species, wilds.zones.iter().chain(asleep.iter().map(|(zone, n)| (zone, n))), &wilds.herds)
            .await?;
        tracing::info!(
            "🦌 {} zone(s) awake (+{}, -{}), {} herds, {} animals",
            wilds.zones.len(),
            woken.len(),
            asleep.len(),
            wilds.herds.len(),
            wilds.herds.iter().map(|herd| u32::from(herd.count)).sum::<u32>()
        );
        Ok(true)
    }

    async fn pens(&self) -> Result<HashMap<GridCell, Pen>, sqlx::Error> {
        let here: Vec<u64> = self.watched.lock().await.keys().copied().collect();
        let flocks = load_flocks(&self.pool, &here).await?.into_iter();
        Ok(flocks.map(|(building, player, view)| (view.cell, Pen { building, player, view })).collect())
    }

    /// The player changed something for their flocks or their fields.
    pub async fn look_again(&self) {
        if let Err(e) = self.look().await {
            tracing::error!("The wild animals: {e}");
        }
        self.show().await;
    }

    /// What the herds find on the cells that people use, and the fields with a fence.
    async fn works(&self) -> Result<(HashMap<GridCell, Ground>, HashSet<GridCell>), sqlx::Error> {
        let mut works: HashMap<GridCell, Ground> = HashMap::new();
        let mut fences = HashSet::new();
        for (cell, kind) in all_places(&self.pool).await? {
            let flock = BuildingTypeEnum::from_id(kind).and_then(Flock::of);
            works.insert(cell, flock.map_or(Ground::Village, Flock::ground));
        }
        let now = now();
        for mut field in all_crops(&self.pool).await? {
            let Some(plant) = field.crop.and_then(|id| self.game.farming.plant(id)) else { continue };
            let climate = Climate::now(self.world.chunk_mean(&field.chunk), self.speed());
            field.pass(Some(plant), &climate, ((now - field.computed_at) / 86_400.0).max(0.0));
            let ground = match (plant, field.state, stage(field.growth)) {
                (Plant::Orchard(_), FieldState::Sown, _) if field.age_days < FARMING.orchard_first_days => {
                    Ground::YoungOrchard
                }
                (Plant::Orchard(_), FieldState::Sown, _) => Ground::Orchard,
                (_, FieldState::Sown, Stage::Ripe) => Ground::RipeField,
                (_, FieldState::Sown, Stage::Sprout | Stage::Green | Stage::Flower) => Ground::GreenField,
                _ => Ground::Bare,
            };
            works.insert(field.cell, ground);
            if field.fenced {
                fences.insert(field.cell);
            }
        }
        Ok((works, fences))
    }

    /// Some days go by in the zones awake.
    pub async fn grow(&self, days: u32) -> Result<(), sqlx::Error> {
        let mut wilds = self.wilds.lock().await;
        let mut db = self.pool.acquire().await?;
        let zones: Vec<Zone> = wilds.zones.keys().copied().collect();
        for zone in zones {
            let count = wilds.zones[&zone].clone();
            let count = grow_zone(&mut db, &self.world, &self.game.species, zone, count, days).await?;
            wilds.zones.insert(zone, count);
            wilds.settle(&self.game.species, zone, &self.moment(), self.speed(), false);
        }
        Ok(())
    }

    /// The herds that have arrived go on. Gives how many.
    pub async fn step(&self) -> usize {
        self.wilds.lock().await.step(&self.game.species, &self.moment(), self.speed())
    }

    /// For trials: people of each player who came half a minute ago meet animals, wherever those are.
    async fn bring(&self) {
        let Some(slug) = &self.dev.encounter else { return };
        let Some(one) = self.game.species.iter().find(|one| one.slug == *slug) else { return };
        let mut wilds = self.wilds.lock().await;
        for (player, watched) in self.watched.lock().await.iter_mut() {
            if watched.since.is_none_or(|since| since.elapsed() < Duration::from_secs(30)) {
                continue;
            }
            watched.since = None;
            let theirs: Vec<Outsider> = wilds.outsiders.iter().filter(|who| who.player == *player).copied().collect();
            let Some(first) = theirs.first() else { continue };
            let people = theirs.iter().filter(|who| who.cell == first.cell).take(2).map(|who| who.id).collect();
            let (meeting, pack) = match one.params.temper {
                Temper::Pack => (Meeting::TheyFollow, 5),
                _ => (Meeting::ItStandsUp, 1),
            };
            wilds.deeds.push(Deed::Met {
                species: one.id,
                meeting,
                stress: 10.0,
                player: *player,
                people,
                until: now() + 3600.0,
                cell: first.cell,
                distance: 1,
                pack,
            });
        }
    }

    /// Writes the raids, and gives the encounters.
    pub async fn take_deeds(&self) -> Vec<Deed> {
        let deeds = std::mem::take(&mut self.wilds.lock().await.deeds);
        for deed in &deeds {
            if let Deed::Raid { building, raid } = deed
                && let Err(e) = save_raid(&self.pool, *building, raid).await
            {
                tracing::error!("Raid on building {building} not written: {e}");
            }
        }
        deeds.into_iter().filter(|deed| matches!(deed, Deed::Met { .. })).collect()
    }

    /// Writes what was eaten in the fields, and tells everyone.
    pub async fn eat(&self) -> Result<(), sqlx::Error> {
        let eaten: Vec<(GridCell, f64)> = self.wilds.lock().await.eaten.drain().collect();
        if !eaten.is_empty() {
            let fields = eat(&self.pool, &eaten).await?;
            self.bridge.send(BridgeEvent::BroadcastFields { fields });
        }
        Ok(())
    }

    /// A player comes: they know of no herd yet.
    pub async fn watch(&self, player_id: u64) {
        self.watched.lock().await.insert(player_id, Watched { since: Some(Instant::now()), ..Default::default() });
        if let Err(e) = self.open_eyes().await {
            tracing::error!("What player {player_id} sees: {e}");
        }
        self.show().await;
    }

    pub async fn leave(&self, player_id: u64) {
        self.watched.lock().await.remove(&player_id);
    }

    /// Looks where the people of the players are.
    pub async fn open_eyes(&self) -> Result<(), sqlx::Error> {
        let mut watched = self.watched.lock().await;
        if watched.is_empty() {
            return Ok(());
        }
        let players: Vec<u64> = watched.keys().copied().collect();
        let mut eyes = eyes(&self.pool, &players).await?;
        for (player, watched) in watched.iter_mut() {
            watched.eyes = eyes.remove(player).unwrap_or_default();
        }
        Ok(())
    }

    /// Tells each player what their people see, when it changed.
    pub async fn show(&self) {
        let wilds = self.wilds.lock().await;
        for (player_id, Watched { eyes, told, flocks, .. }) in self.watched.lock().await.iter_mut() {
            let seen = wilds.seen_by(eyes, &self.game.species, &self.moment(), self.speed());
            if seen != *told {
                *told = seen.clone();
                self.bridge.send(BridgeEvent::SendWildlife { player_id: *player_id, seen });
            }
            let theirs = wilds.pens.values().filter(|pen| pen.player == Some(*player_id));
            let mut theirs: Vec<_> = theirs.map(|pen| pen.view.clone()).collect();
            theirs.sort_by_key(|view| (view.cell.q, view.cell.r));
            if theirs != flocks.0 {
                flocks.0 = theirs;
                self.bridge.send(BridgeEvent::SendFlocks { player_id: *player_id, flocks: flocks.clone() });
            }
        }
    }

    pub async fn write(&self) -> Result<(), sqlx::Error> {
        let wilds = self.wilds.lock().await;
        save_wildlife(&self.pool, &self.game.species, wilds.zones.iter(), &wilds.herds).await
    }

    /// Never ends. A failure of the database is told, and tried again a minute later.
    async fn run(&self, fights: &Arc<Fights>) {
        let today = || (now() / 86_400.0) as u64;
        let (mut looked, mut written, mut day, mut eyes) = (0.0, now(), today(), 0.0);
        let mut second = tokio::time::interval(Duration::from_secs(1));
        second.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            second.tick().await;
            self.step().await;
            self.bring().await;
            for deed in self.take_deeds().await {
                fights.meet(deed).await;
            }
            if now() - eyes >= EYES {
                eyes = now();
                if let Err(e) = self.open_eyes().await {
                    tracing::error!("What the players see: {e}");
                }
            }
            self.show().await;
            if now() - looked < LOOK {
                continue;
            }
            looked = now();
            let result = async {
                self.eat().await?;
                if today() != day {
                    self.grow(((today() - day) as f64 * self.speed()) as u32).await?;
                    day = today();
                }
                if self.look().await? {
                    written = now();
                } else if now() - written >= WRITE {
                    self.write().await?;
                    written = now();
                }
                Ok::<_, sqlx::Error>(())
            };
            if let Err(e) = result.await {
                tracing::error!("Wild animals: {e}");
            }
        }
    }
}

/// Lets the herds live, and writes them when the server is stopped with Ctrl+C.
pub fn start_wildlife(keeper: Arc<Keeper>, fights: Arc<Fights>) {
    let running = keeper.clone();
    tokio::spawn(async move { running.run(&fights).await });
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_err() {
            return;
        }
        if let Err(e) = keeper.eat().await {
            tracing::error!("What was eaten is not written: {e}");
        }
        match keeper.write().await {
            Ok(()) => tracing::info!("✓ Wild animals written, stopping"),
            Err(e) => tracing::error!("Wild animals not written: {e}"),
        }
        std::process::exit(0);
    });
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()
}
