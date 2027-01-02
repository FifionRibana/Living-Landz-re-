//! Generations: people die, form couples, have children who grow up and take their place.

use shared::people::{
    Relative, Stats, Trait, dying, room_for_a_child, settings, within, worth_a_warning,
};
use shared::protocol::people::LifeEvent;
use shared::{ProfessionEnum, TerrainChunkId, grid::GridCell};
use sqlx::{PgConnection, Row};

use super::PopulationSystem;
use super::life::{FRENCH, News};
use crate::database::tables::{
    Goods, Place, Worker, birth_of, give_traits, hold, load_workers, remember, transfer,
    write_birth,
};
use crate::units::PortraitGenerator;

/// Someone of the domain. A child stands nowhere on the map.
struct One {
    relative: Relative,
    first_name: String,
    last_name: String,
    placed: bool,
    fights: bool,
}

impl One {
    fn id(&self) -> i64 {
        self.relative.id
    }

    fn name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

impl PopulationSystem {
    /// What the hours just lived bring to families. The names go to `news`.
    pub(super) async fn generations(
        &self,
        domain: i64,
        lord: u64,
        news: &mut News,
    ) -> Result<(), sqlx::Error> {
        let years = news.hours / 24.0 / settings::DAYS_PER_YEAR;
        let mut people = everyone(&mut *self.db_tables.pool.acquire().await?, domain, lord).await?;
        let dies = |one: &One| {
            let fights = one.fights;
            let one = &one.relative;
            !one.lord && !fights && rand::random::<f64>() < within(years, dying(one.age))
        };
        let (dead, alive): (Vec<One>, Vec<One>) = people.into_iter().partition(dies);
        people = alive;
        if !dead.is_empty() {
            // Their work first: it still counts them.
            let ids: Vec<u64> = dead.iter().map(|one| one.id() as u64).collect();
            self.action_processor.leave_work(&ids).await;
            news.dead = ids;
        }

        let mut tx = self.db_tables.pool.begin().await?;
        hold(&mut tx, &[Place::Person(lord)]).await?;
        for one in &dead {
            bury(&mut tx, domain, lord, one, &people, news).await?;
        }
        if !dead.is_empty() {
            // Some lost their partner in this very pass.
            for one in &mut people {
                let partner = one.relative.partner;
                if dead.iter().any(|gone| Some(gone.id()) == partner) {
                    one.relative.widowed = Some(0.0);
                }
            }
        }
        marry(&mut tx, years, &mut people, news).await?;
        self.bear(&mut tx, domain, years, &people, news).await?;
        self.warn_of_the_heirless(&mut tx, years, &people, news).await?;
        tx.commit().await?;

        for one in people.iter().filter(|one| !one.placed && one.relative.grown()) {
            if self.come_of_age(domain, lord, one).await? {
                news.grown.push(one.id() as u64);
                news.family.push(format!("{} a 18 ans et cherche un métier", one.name()));
            }
        }
        Ok(())
    }

    async fn bear(
        &self,
        db: &mut PgConnection,
        domain: i64,
        years: f64,
        people: &[One],
        news: &mut News,
    ) -> Result<(), sqlx::Error> {
        let alive = |id: Option<i64>| people.iter().find(|one| Some(one.id()) == id);
        let mut population: i32 = sqlx::query_scalar(
            "SELECT population FROM organizations.organizations WHERE id = $1 FOR UPDATE",
        )
        .bind(domain)
        .fetch_one(&mut *db)
        .await?;
        let mut known = people.iter().filter(|one| !one.relative.lord).count() as i32;
        for mother in people.iter().filter(|one| !one.relative.man && one.placed) {
            let Some(father) = alive(mother.relative.partner) else { continue };
            let ages: Vec<f64> = sqlx::query_scalar(
                "SELECT (extract(epoch FROM now() - born_at) / 86400 / $3)::float8
                 FROM units.units WHERE mother_id = $1 AND father_id = $2",
            )
            .bind(mother.id())
            .bind(father.id())
            .bind(settings::DAYS_PER_YEAR)
            .fetch_all(&mut *db)
            .await?;
            if !mother.relative.may_bear(&father.relative, &ages, news.ration)
                || !room_for_a_child(population, known, news.beds)
                || rand::random::<f64>() >= within(years, settings::BIRTH_PER_YEAR)
            {
                continue;
            }
            let child = self.birth(db, domain, father, mother).await?;
            (population, known) = (population + 1, known + 1);
            for parent in [father, mother] {
                remember(db, parent.id() as u64, LifeEvent::Child(child.clone())).await?;
            }
            news.family.push(format!(
                "{} et {} ont un enfant : {child}",
                mother.first_name, father.first_name
            ));
        }
        Ok(())
    }

    /// Gives the first name.
    async fn birth(
        &self,
        db: &mut PgConnection,
        domain: i64,
        father: &One,
        mother: &One,
    ) -> Result<String, sqlx::Error> {
        let man = rand::random::<bool>();
        let (gender, name) = if man {
            ("male", self.name_generator.generate_male_first_name())
        } else {
            ("female", self.name_generator.generate_female_first_name())
        };
        let (variant, avatar) =
            PortraitGenerator::generate_variant_and_url(gender, ProfessionEnum::Unknown);
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO units.units (first_name, last_name, gender, avatar_url,
                 portrait_variant_id, profession_id, born_at, father_id, mother_id)
             VALUES ($1, $2, $3, $4, $5, $6, now(), $7, $8) RETURNING id",
        )
        .bind(&name)
        .bind(&father.last_name)
        .bind(gender)
        .bind(avatar)
        .bind(variant)
        .bind(ProfessionEnum::Unknown.to_id())
        .bind(father.id())
        .bind(mother.id())
        .fetch_one(&mut *db)
        .await?;
        let rows = sqlx::query("SELECT * FROM units.unit_base_stats WHERE unit_id = ANY($1)")
            .bind([father.id(), mother.id()].as_slice())
            .fetch_all(&mut *db)
            .await?;
        // Someone without statistics has no line: the average then.
        let birth = |i: usize| rows.get(i).map_or(Stats::all(settings::LORD_STAT), birth_of);
        let stats = Stats::inherited(&birth(0), &birth(1), rand::random::<f64>);
        write_birth(db, id, &stats).await?;

        let theirs: Vec<String> = sqlx::query_scalar(
            "SELECT t.slug FROM units.unit_traits k JOIN units.traits t ON t.id = k.trait_id
             WHERE k.unit_id = ANY($1) AND t.kind = 'trait'",
        )
        .bind([father.id(), mother.id()].as_slice())
        .fetch_all(&mut *db)
        .await?;
        let theirs: Vec<Trait> = theirs.iter().filter_map(|slug| Trait::from_slug(slug)).collect();
        let traits = shared::people::Character::at_birth(&theirs, rand::random::<f64>);
        give_traits(db, id as u64, &traits).await?;
        sqlx::query(
            "UPDATE units.unit_traits k SET inherited_from = p.unit_id FROM units.unit_traits p
             WHERE k.unit_id = $1 AND p.trait_id = k.trait_id AND p.unit_id = ANY($2)",
        )
        .bind(id)
        .bind([father.id(), mother.id()].as_slice())
        .execute(&mut *db)
        .await?;

        sqlx::query("INSERT INTO organizations.members (organization_id, unit_id) VALUES ($1, $2)")
            .bind(domain)
            .bind(id)
            .execute(&mut *db)
            .await?;
        count_one(db, domain, 1).await?;
        remember(db, id as u64, LifeEvent::Birth).await?;
        Ok(name)
    }

    /// They stand where there is a free place, or else beside a parent or the lord.
    async fn come_of_age(&self, domain: i64, lord: u64, one: &One) -> Result<bool, sqlx::Error> {
        let id = one.id() as u64;
        let units = &self.db_tables.units;
        let free = self.find_cell_with_free_slot(domain as u64).await.ok();
        let beside = match free {
            Some((cell, chunk, _)) => Some((cell, chunk)),
            None => sqlx::query_as::<_, (i32, i32, i32, i32)>(
                "SELECT current_cell_q, current_cell_r, current_chunk_x, current_chunk_y
                 FROM units.units WHERE id IN ($1, $2, $3) AND current_cell_q IS NOT NULL
                 ORDER BY id = $3 LIMIT 1",
            )
            .bind(one.relative.mother)
            .bind(one.relative.father)
            .bind(lord as i64)
            .fetch_optional(&self.db_tables.pool)
            .await?
            .map(|(q, r, x, y)| (GridCell { q, r }, TerrainChunkId { x, y })),
        };
        let Some((cell, chunk)) = beside else { return Ok(false) };
        if let Err(e) = units.update_unit_position(id, &cell, &chunk).await {
            tracing::error!("Failed to find a place for {}: {e}", one.name());
            return Ok(false);
        }
        if let Some((_, _, building)) = free {
            self.assign_random_slot(id, &cell, &chunk, building).await;
        }
        let mut db = self.db_tables.pool.acquire().await?;
        // Fatigue and stress count from today.
        sqlx::query("UPDATE units.unit_derived_stats SET felt_at = now() WHERE unit_id = $1")
            .bind(one.id())
            .execute(&mut *db)
            .await?;
        remember(&mut db, id, LifeEvent::Grown).await?;
        Ok(true)
    }

    async fn warn_of_the_heirless(
        &self,
        db: &mut PgConnection,
        years: f64,
        people: &[One],
        news: &mut News,
    ) -> Result<(), sqlx::Error> {
        let old = |one: &&One| {
            let age = one.relative.age;
            one.placed && !one.relative.lord && worth_a_warning(age - years, age)
        };
        let old: Vec<&One> = people.iter().filter(old).collect();
        if old.is_empty() {
            return Ok(());
        }
        let catalogue = &self.game_state.people;
        let ids: Vec<u64> =
            people.iter().filter(|one| one.placed).map(|one| one.id() as u64).collect();
        let workers = load_workers(db, catalogue, &ids).await?;
        for one in old {
            let Some(master) = workers.iter().find(|worker| worker.id == one.id() as u64) else {
                continue;
            };
            let Some(skill) = catalogue.trade(master.profession.to_id()).main else { continue };
            let follows = |worker: &Worker| {
                worker.id != master.id && worker.level(skill) >= settings::COMPANION
            };
            if master.level(skill) < settings::MASTER
                || master.teaches
                || workers.iter().any(follows)
            {
                continue;
            }
            let name = self.game_state.get_translation("skill", skill.into(), "name", FRENCH);
            news.warnings.push(format!(
                "{} a {} ans, et personne ne peut lui succéder. Compétence menacée : {}",
                one.name(),
                one.relative.age as i32,
                name.unwrap_or_default()
            ));
        }
        Ok(())
    }
}

/// Those who fight are not taken by age before the end.
async fn everyone(db: &mut PgConnection, domain: i64, lord: u64) -> Result<Vec<One>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT u.id, u.first_name, u.last_name, u.gender, u.id = $2 AS lord,
                u.current_cell_q IS NOT NULL AS placed, u.father_id, u.mother_id, u.partner_id,
                (extract(epoch FROM now() - u.born_at) / 86400)::float8 AS days,
                (extract(epoch FROM now() - p.died_at) / 86400)::float8 AS widowed,
                d.happiness,
                EXISTS (SELECT FROM combat.fighters f WHERE f.unit_id = u.id AND f.outcome IS NULL) AS fights
         FROM units.units u JOIN units.unit_derived_stats d ON d.unit_id = u.id
         LEFT JOIN units.units p ON p.id = u.partner_id
         WHERE u.id = $2 OR u.id IN (
             SELECT unit_id FROM organizations.members WHERE organization_id = $1)
         ORDER BY u.id",
    )
    .bind(domain)
    .bind(lord as i64)
    .fetch_all(db)
    .await?;
    let read = |row: &sqlx::postgres::PgRow| One {
        relative: Relative {
            id: row.get("id"),
            age: row.get::<f64, _>("days") / settings::DAYS_PER_YEAR,
            man: row.get::<&str, _>("gender") == "male",
            lord: row.get("lord"),
            father: row.get("father_id"),
            mother: row.get("mother_id"),
            partner: row.get("partner_id"),
            widowed: row
                .get::<Option<f64>, _>("widowed")
                .map(|days| days / settings::DAYS_PER_YEAR),
            happiness: row.get("happiness"),
        },
        first_name: row.get("first_name"),
        last_name: row.get("last_name"),
        placed: row.get("placed"),
        fights: row.get("fights"),
    };
    Ok(rows.iter().map(read).collect())
}

/// Someone fell in a fight. Gives what the player reads; nothing if they are gone already.
pub(crate) async fn bury_fallen(
    db: &mut PgConnection,
    lord: u64,
    unit: u64,
) -> Result<Option<String>, sqlx::Error> {
    let domain: Option<i64> = sqlx::query_scalar(
        "SELECT o.id FROM organizations.organizations o JOIN organizations.members m ON m.organization_id = o.id
         WHERE o.leader_unit_id = $1 AND m.unit_id = $2 AND o.organization_type_id BETWEEN 1 AND 19",
    )
    .bind(lord as i64)
    .bind(unit as i64)
    .fetch_optional(&mut *db)
    .await?;
    let Some(domain) = domain else { return Ok(None) };
    let mut people = everyone(db, domain, lord).await?;
    let Some(i) = people.iter().position(|one| one.id() == unit as i64) else { return Ok(None) };
    let dead = people.remove(i);
    let mut news = News::default();
    bury(db, domain, lord, &dead, &people, &mut news).await?;
    Ok(news.family.pop())
}

async fn count_one(db: &mut PgConnection, domain: i64, more: i32) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE organizations.organizations SET population = greatest(population + $2, 0)
         WHERE id = $1",
    )
    .bind(domain)
    .bind(more)
    .execute(db)
    .await?;
    Ok(())
}

/// The dead leave the domain and the map, not the memory of the others.
async fn bury(
    db: &mut PgConnection,
    domain: i64,
    lord: u64,
    dead: &One,
    people: &[One],
    news: &mut News,
) -> Result<(), sqlx::Error> {
    let id = dead.id();
    // The master or the apprentices of the moment.
    let at_work: Vec<i64> = sqlx::query_scalar(
        "SELECT CASE WHEN master_id = $1 THEN apprentice_id ELSE master_id END
         FROM units.mentorships
         WHERE ended_at IS NULL AND master_id IS NOT NULL AND $1 IN (master_id, apprentice_id)",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    let from = Place::Person(dead.id() as u64);
    transfer(db, Goods::All { from }, Some(Place::Person(lord))).await?;
    news.stock_changed = true;
    for change in [
        "UPDATE units.mentorships SET ended_at = now()
         WHERE ended_at IS NULL AND $1 IN (master_id, apprentice_id)",
        "UPDATE units.unit_professions SET ended_at = now() WHERE unit_id = $1 AND ended_at IS NULL",
        "DELETE FROM units.unit_equipment WHERE unit_id = $1",
        "DELETE FROM organizations.officers WHERE unit_id = $1",
        "DELETE FROM organizations.members WHERE unit_id = $1",
        "UPDATE units.units SET died_at = now(), working_on_action_id = NULL,
             current_cell_q = NULL, current_cell_r = NULL, current_chunk_x = NULL,
             current_chunk_y = NULL, slot_type = NULL, slot_index = NULL
         WHERE id = $1",
    ] {
        sqlx::query(change).bind(id).execute(&mut *db).await?;
    }
    count_one(db, domain, -1).await?;

    let lost = &dead.relative;
    let ids: Vec<u64> = people.iter().map(|one| one.id() as u64).collect();
    let mourning = |one: &One| {
        let other = &one.relative;
        let family = lost.partner == Some(other.id)
            || other.partner == Some(id)
            || [lost.father, lost.mother].contains(&Some(other.id))
            || [other.father, other.mother].contains(&Some(id));
        if family {
            Some(settings::GRIEF)
        } else {
            at_work.contains(&other.id).then_some(settings::GRIEF_AT_WORK)
        }
    };
    let mourners: Vec<(u64, f64)> = ids
        .iter()
        .zip(people)
        .filter_map(|(id, one)| Some((*id, mourning(one)?)))
        .collect();
    let name = dead.name();
    for (id, points) in mourners {
        shock(db, id, points).await?;
        remember(db, id, LifeEvent::Grief(name.clone())).await?;
    }
    let died = if lost.man { "est mort" } else { "est morte" };
    news.family.push(format!("{name} {died} à {} ans", lost.age as i32));
    Ok(())
}

async fn shock(db: &mut PgConnection, id: u64, points: f64) -> Result<(), sqlx::Error> {
    let catalogue = shared::people::Catalogue::default();
    let Some(one) = load_workers(db, &catalogue, &[id]).await?.pop() else { return Ok(()) };
    let mut condition = one.condition;
    condition.shock(points, &one.now(), &one.around);
    sqlx::query("UPDATE units.unit_derived_stats SET stress = $2 WHERE unit_id = $1")
        .bind(id as i64)
        .bind(condition.stress)
        .execute(db)
        .await?;
    Ok(())
}

async fn marry(
    db: &mut PgConnection,
    years: f64,
    people: &mut [One],
    news: &mut News,
) -> Result<(), sqlx::Error> {
    for i in 0..people.len() {
        let suits = |other: &One| {
            people[i].placed
                && people[i].relative.man
                && other.placed
                && people[i].relative.suits(&other.relative)
        };
        let choices: Vec<usize> = (0..people.len()).filter(|&j| suits(&people[j])).collect();
        if choices.is_empty() || rand::random::<f64>() >= within(years, settings::COUPLE_PER_YEAR) {
            continue;
        }
        let j = choices[rand::random_range(0..choices.len())];
        for (one, other) in [(i, j), (j, i)] {
            let (id, partner) = (people[one].id(), people[other].id());
            sqlx::query("UPDATE units.units SET partner_id = $2 WHERE id = $1")
                .bind(id)
                .bind(partner)
                .execute(&mut *db)
                .await?;
            remember(db, id as u64, LifeEvent::Couple(people[other].first_name.clone())).await?;
            let relative = &mut people[one].relative;
            (relative.partner, relative.widowed) = (Some(partner), None);
        }
        news.family.push(format!(
            "{} et {} forment un couple",
            people[i].first_name, people[j].first_name
        ));
    }
    Ok(())
}
