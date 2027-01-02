//! The people of a domain live: they eat, they feel better or worse, they come and go. Time is
//! counted by the hours gone by, so a stop of the server is made up for.

use shared::goods::building_level;
use shared::people::{
    Catalogue, Domain, Dweller, Home, NeedRule, Satisfaction, Trait, comforts, lacks, settings,
    soothes,
};
use shared::territory::Rank;
use shared::{BuildingTypeEnum, OrganizationType, ProfessionEnum};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};

use super::PopulationSystem;
use super::stores::{close_stores, open_stores};
use crate::database::tables::{Place, feel, hold};
use crate::networking::server::bridge::BridgeEvent;

/// The language of the messages.
pub(super) const FRENCH: i16 = 1;
/// Crises and cures told one by one in a pass.
const MOST_TOLD: usize = 4;

/// What changed in a pass, for the player.
#[derive(Default)]
pub(super) struct News {
    pub warnings: Vec<String>,
    /// Crises and cures.
    pub told: Vec<String>,
    /// Couples, births and deaths.
    pub family: Vec<String>,
    /// Who left, and their name.
    pub gone: Vec<(u64, String)>,
    pub dead: Vec<u64>,
    /// Those who came of age.
    pub grown: Vec<u64>,
    /// The lord has more or fewer goods.
    pub stock_changed: bool,
    /// The hours lived, the share of their food that people had, and the beds.
    pub hours: f64,
    pub ration: f64,
    pub beds: i32,
}

/// `buildings`: those that are open, with their condition.
fn home(rank: i16, month: u32, buildings: &[(BuildingTypeEnum, f32)]) -> (Home, bool) {
    let mut home = Home {
        rank,
        cold: month >= settings::COLD_MONTHS.0 || month <= settings::COLD_MONTHS.1,
        ..Default::default()
    };
    let mut soothed = false;
    for &(kind, condition) in buildings {
        let comfort = if kind == BuildingTypeEnum::Campement { settings::TENT } else { 1.0 };
        let comfort = comfort * building_level(condition.into()).comfort;
        home.beds.push((kind.housing_capacity(), comfort));
        let [faith, care, leisure] = comforts(kind);
        home.faith += faith;
        home.care += care;
        home.leisure += leisure;
        soothed |= soothes(kind);
    }
    (home, soothed)
}

impl PopulationSystem {
    /// Live the whole hours gone by since the last pass. Gives those who came of age.
    pub(super) async fn live(&self, org_id: u64, lord: u64) -> Result<Vec<u64>, String> {
        let news = self.live_hours(org_id as i64, lord).await;
        let Some(mut news) = news.map_err(|e| format!("Failed to live: {e}"))? else {
            return Ok(Vec::new());
        };
        let left: Vec<u64> = news.gone.iter().map(|(id, _)| *id).collect();
        if !left.is_empty() {
            // Their work first: it still counts them.
            self.action_processor.leave_work(&left).await;
            let ids: Vec<i64> = left.iter().map(|&id| id as i64).collect();
            sqlx::query("DELETE FROM units.units WHERE id = ANY($1) AND NOT is_lord")
                .bind(&ids)
                .execute(&self.db_tables.pool)
                .await
                .map_err(|e| format!("Failed to let people go: {e}"))?;
        }
        self.generations(org_id as i64, lord, &mut news)
            .await
            .map_err(|e| format!("Failed to live as families: {e}"))?;
        let Ok(player_id) = self.get_player_id(lord).await else {
            return Ok(news.grown);
        };
        if news.stock_changed {
            self.action_processor.show_stock(player_id, lord).await;
        }
        let gone = [left, news.dead].concat();
        if !gone.is_empty() {
            self.bridge_sender.send(BridgeEvent::SendUnitsGone { player_id, unit_ids: gone });
        }
        let gone = news.gone.iter().map(|(_, name)| format!("{name} a quitté votre domaine"));
        // After a long stop, there may be a lot to tell.
        let more = news.told.len().saturating_sub(MOST_TOLD);
        news.told.truncate(MOST_TOLD);
        if more > 0 {
            news.told.push(format!("Et {more} autres crises ou guérisons parmi vos gens"));
        }
        for reason in gone.chain(news.family).chain(news.told).chain(news.warnings) {
            self.bridge_sender.send(BridgeEvent::SendActionError { player_id, reason });
        }
        Ok(news.grown)
    }

    /// Nothing when less than an hour went by.
    async fn live_hours(&self, domain: i64, lord: u64) -> Result<Option<News>, sqlx::Error> {
        let speed = self.dev_config.speed_factor() as f64;
        let catalogue = &self.game_state.people;
        let mut tx = self.db_tables.pool.begin().await?;
        hold(&mut tx, &[Place::Person(lord)]).await?;
        let row = sqlx::query(
            "SELECT (extract(epoch FROM now() - lived_until) / 3600)::float8 AS hours
             FROM organizations.organizations WHERE id = $1 FOR UPDATE",
        )
        .bind(domain)
        .fetch_one(&mut *tx)
        .await?;
        let gone_by = (row.get::<f64, _>("hours") * speed).floor();
        if gone_by < 1.0 {
            return Ok(None);
        }
        let hours = gone_by.min(settings::CATCH_UP_DAYS * 24.0) as u32;

        let OpenDomain { domain: mut lived, population, soothed, people } =
            open_domain(&mut tx, catalogue, domain, lord).await?;
        let ids: Vec<i64> = people.iter().map(|one| one.0).collect();
        let (notables, anonymous, rank) =
            (lived.notables.clone(), lived.inhabitants, lived.home.rank);
        let known = notables.iter().filter(|one| !one.lord && !one.child).count() as i32;
        let crowd_before = lived.crowd.unhappy_days;
        lived.live(catalogue, hours, rand::random::<f64>);

        close_stores(&mut tx, catalogue, domain, lord, &lived.stores).await?;
        sqlx::query("UPDATE organizations.surveys SET food = $2 WHERE organization_id = $1 AND outcome IS NULL")
            .bind(domain)
            .bind(lived.pack)
            .execute(&mut *tx)
            .await?;
        // After the meals: what was eaten meanwhile did not rot.
        let processor = &self.action_processor;
        let rotten = match processor.keeping(&mut tx, lord).await? {
            Some(keeping) => processor.keep_goods(&mut tx, lord, &keeping).await?,
            None => false,
        };
        save_people(&mut tx, &catalogue.needs, domain, &ids, &lived, soothed).await?;
        let left = lived.notables.iter().filter(|one| one.gone).count() as i32;
        sqlx::query(
            "UPDATE organizations.organizations SET
                 population = $2, population_happiness = $3, population_unhappy_days = $4,
                 lived_until = CASE WHEN $5 THEN now()
                               ELSE lived_until + interval '1 hour' * $6 END
             WHERE id = $1",
        )
        .bind(domain)
        .bind((population + lived.inhabitants - anonymous - left).max(0))
        .bind(lived.crowd.happiness)
        .bind(lived.crowd.unhappy_days)
        .bind(f64::from(hours) < gone_by)
        .bind(f64::from(hours) / speed)
        .execute(&mut *tx)
        .await?;
        // The factor of the development mode makes people older too, and mournings shorter.
        let faster = f64::from(hours) - gone_by / speed;
        if faster > 0.0 {
            sqlx::query(
                "UPDATE units.units SET born_at = born_at - interval '1 hour' * $2,
                                        died_at = died_at - interval '1 hour' * $2
                 WHERE id = ANY($1) OR (died_at IS NOT NULL AND id IN (
                     SELECT partner_id FROM units.units WHERE id = ANY($1)))",
            )
            .bind(&ids)
            .bind(faster)
            .execute(&mut *tx)
            .await?;
        }
        // Last, for stress depends on happiness. Children have neither work nor crises.
        let grown = ids.iter().zip(&lived.notables).filter(|(_, one)| !one.child);
        let all: Vec<u64> = grown.map(|(&id, _)| id as u64).collect();
        feel(&mut tx, &all, self.dev_config.speed_factor()).await?;
        let staying = ids.iter().zip(&lived.notables).filter(|(_, one)| !one.gone && !one.child);
        let there: Vec<i64> = staying.map(|(&id, _)| id).collect();
        let days = f64::from(hours) / 24.0;
        let mut news = News {
            hours: hours.into(),
            ration: lived.meal.ration,
            beds: lived.home.beds.iter().map(|bed| bed.0 as i32).sum(),
            ..Default::default()
        };
        news.told = self.heal(&mut tx, &there, &lived.home, days).await?;
        news.told.extend(self.break_down(&mut tx, &there).await?);
        tx.commit().await?;

        let warned = |before: f64, now: f64| {
            before < settings::WARN_AFTER_DAYS && now >= settings::WARN_AFTER_DAYS
        };
        let missing = |satisfaction: &Satisfaction| -> String {
            let names = lacks(&catalogue.needs, satisfaction, rank).into_iter().filter_map(|need| {
                self.game_state.get_translation("need", i32::from(need.id), "name", FRENCH)
            });
            names.take(3).map(|name| name.to_lowercase()).collect::<Vec<_>>().join(", ")
        };
        let mut leaving: Vec<(String, String)> = Vec::new();
        for (((id, name), before), now) in people.into_iter().zip(&notables).zip(&lived.notables) {
            if now.gone {
                news.gone.push((id as u64, name));
            } else if !now.lord && !now.child && known > settings::LAST_ONES
                && warned(before.unhappy_days, now.unhappy_days)
            {
                leaving.push((name, missing(&now.satisfaction)));
            }
        }
        if let Some((first, missing)) = leaving.first() {
            let who = match leaving.len() {
                1 => format!("{first} songe"),
                2 => format!("{first} et {} songent", leaving[1].0),
                n => format!("{first} et {} autres notables songent", n - 1),
            };
            news.warnings.push(format!("{who} à partir. Ce qui manque : {missing}"));
        }
        if population > settings::LAST_ONES && warned(crowd_before, lived.crowd.unhappy_days) {
            let missing = missing(&lived.crowd.satisfaction);
            news.warnings.push(format!("Des habitants songent à partir. Ce qui manque : {missing}"));
        }
        news.stock_changed = rotten || !lived.stores.used.is_empty();
        tracing::debug!("Domain {domain} lived {hours} h, happiness {:.0}", lived.crowd.happiness);
        Ok(Some(news))
    }
}

/// A domain as the database keeps it, about to live.
pub(crate) struct OpenDomain {
    pub domain: Domain,
    pub population: i32,
    /// A tavern, a temple or baths are at hand.
    pub soothed: bool,
    /// Number and name of the notables, in the order of the domain.
    pub people: Vec<(i64, String)>,
}

pub(crate) async fn open_domain(
    db: &mut PgConnection,
    catalogue: &Catalogue,
    domain: i64,
    lord: u64,
) -> Result<OpenDomain, sqlx::Error> {
    let row = sqlx::query(
        "SELECT population, organization_type_id, population_happiness,
                population_unhappy_days, extract(month FROM now())::int AS month
         FROM organizations.organizations WHERE id = $1",
    )
    .bind(domain)
    .fetch_one(&mut *db)
    .await?;
    let buildings: Vec<(i32, f32)> = sqlx::query_as(
        "SELECT b.building_type_id, b.condition FROM buildings.buildings_base b
         JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
         WHERE t.organization_id = $1 AND b.is_built AND b.condition >= 1",
    )
    .bind(domain)
    .fetch_all(&mut *db)
    .await?;
    let buildings: Vec<_> = buildings
        .into_iter()
        .filter_map(|(kind, condition)| Some((BuildingTypeEnum::from_id(kind as i16)?, condition)))
        .collect();
    let rank = Rank::of(OrganizationType::from_id(row.get("organization_type_id"))) as i16;
    let (home, soothed) = home(rank, row.get::<i32, _>("month") as u32, &buildings);

    let people = sqlx::query(
        "SELECT u.id, u.first_name || ' ' || u.last_name AS name, u.id = $2 AS lord,
                u.current_cell_q IS NULL AS child, u.father_id, u.mother_id, u.partner_id,
                u.profession_id = $3 AS settler, d.happiness, d.unhappy_days,
                EXISTS (SELECT FROM organizations.survey_members m WHERE m.unit_id = u.id) AS away,
                ARRAY(SELECT t.slug FROM units.unit_traits k
                      JOIN units.traits t ON t.id = k.trait_id
                      WHERE k.unit_id = u.id) AS traits,
                count(*) OVER (PARTITION BY u.working_on_action_id) > 1
                    AND u.working_on_action_id IS NOT NULL AS in_company
         FROM units.units u JOIN units.unit_derived_stats d ON d.unit_id = u.id
         WHERE u.id = $2 OR u.id IN (
             SELECT unit_id FROM organizations.members WHERE organization_id = $1)
         ORDER BY u.id",
    )
    .bind(domain)
    .bind(lord as i64)
    .bind(ProfessionEnum::Settler.to_id())
    .fetch_all(&mut *db)
    .await?;
    // A couple and its children leave together.
    let couple = |id: i64| {
        let row = people.iter().find(|one| one.get::<i64, _>("id") == id)?;
        let partner = row.get::<Option<i64>, _>("partner_id");
        let there = partner.filter(|id| people.iter().any(|one| one.get::<i64, _>("id") == *id));
        Some(there.map_or(id, |partner| partner.min(id)))
    };
    let household = |one: &PgRow| {
        let parent = |which: &str| one.get::<Option<i64>, _>(which).and_then(couple);
        if one.get("child") {
            parent("mother_id").or_else(|| parent("father_id")).unwrap_or(0)
        } else {
            couple(one.get("id")).unwrap_or(0)
        }
    };
    let notables: Vec<Dweller> = people
        .iter()
        .map(|one| Dweller {
            happiness: one.get("happiness"),
            unhappy_days: one.get("unhappy_days"),
            settler: one.get("settler"),
            character: one
                .get::<Vec<String>, _>("traits")
                .iter()
                .filter_map(|slug| Trait::from_slug(slug))
                .collect(),
            in_company: one.get("in_company"),
            lord: one.get("lord"),
            child: one.get("child"),
            household: household(one),
            away: one.get("away"),
            ..Default::default()
        })
        .collect();

    let pack: Option<f64> =
        sqlx::query_scalar("SELECT food FROM organizations.surveys WHERE organization_id = $1 AND outcome IS NULL")
            .bind(domain)
            .fetch_optional(&mut *db)
            .await?;

    // The notables are among the inhabitants, the lord is not.
    let population: i32 = row.get("population");
    let known = notables.iter().filter(|one| !one.lord).count() as i32;
    let domain = Domain {
        home,
        stores: open_stores(db, catalogue, domain, lord).await?,
        notables,
        crowd: Dweller {
            happiness: row.get("population_happiness"),
            unhappy_days: row.get("population_unhappy_days"),
            ..Default::default()
        },
        inhabitants: (population - known).max(0),
        pack: pack.unwrap_or(0.0),
        ..Default::default()
    };
    let people = people.iter().map(|one| (one.get("id"), one.get("name"))).collect();
    Ok(OpenDomain { domain, population, soothed, people })
}

async fn save_people(
    db: &mut PgConnection,
    rules: &[NeedRule],
    domain: i64,
    ids: &[i64],
    lived: &Domain,
    soothed: bool,
) -> Result<(), sqlx::Error> {
    let of = |value: fn(&Dweller) -> f64| lived.notables.iter().map(value).collect::<Vec<_>>();
    sqlx::query(
        "UPDATE units.unit_derived_stats d
         SET happiness = t.happiness, unhappy_days = t.unhappy_days, soothed = $4
         FROM unnest($1::bigint[], $2::float8[], $3::float8[]) AS t(id, happiness, unhappy_days)
         WHERE d.unit_id = t.id",
    )
    .bind(ids)
    .bind(of(|one| one.happiness))
    .bind(of(|one| one.unhappy_days))
    .bind(soothed)
    .execute(&mut *db)
    .await?;

    // A need that does not count at the moment has no line.
    let lines = |id: i64, one: &Dweller| -> Vec<(i64, i16, f64)> {
        let known = |rule: &NeedRule| Some((id, rule.id, one.satisfaction.get(rule.need)?));
        rules.iter().filter_map(known).collect()
    };
    let known: Vec<_> =
        ids.iter().zip(&lived.notables).flat_map(|(id, one)| lines(*id, one)).collect();
    sqlx::query("DELETE FROM units.unit_needs WHERE unit_id = ANY($1)")
        .bind(ids)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO units.unit_needs (unit_id, need_id, satisfaction)
         SELECT * FROM unnest($1::bigint[], $2::smallint[], $3::float8[])",
    )
    .bind(known.iter().map(|line| line.0).collect::<Vec<_>>())
    .bind(known.iter().map(|line| line.1).collect::<Vec<_>>())
    .bind(known.iter().map(|line| line.2).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;

    let crowd = lines(domain, &lived.crowd);
    sqlx::query("DELETE FROM organizations.population_needs WHERE organization_id = $1")
        .bind(domain)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO organizations.population_needs (organization_id, need_id, satisfaction)
         SELECT $1, * FROM unnest($2::smallint[], $3::float8[])",
    )
    .bind(domain)
    .bind(crowd.iter().map(|line| line.1).collect::<Vec<_>>())
    .bind(crowd.iter().map(|line| line.2).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}
