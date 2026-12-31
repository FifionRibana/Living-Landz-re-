//! What the player looks at before deciding: how people are and why, what a domain lives on, what
//! an order would give. The numbers come from the same rules as the game, which they do not change.

use std::collections::HashMap;

use shared::people::{
    Catalogue, Cause, Character, Explained, Learner, Master, Need, Satisfaction, Skill, Trait,
    Why, cap, days_to, happiness_causes, hours_a_day, lacks, quality_causes, settings,
    speed_at_work, speed_causes, stress_causes, work_quality,
};
use shared::protocol::people::{
    DomainState, ForecastMsg, Lesson, Memory, NeedState, Outcome, PeopleMsg, PersonState,
    RequestForecastMsg, SkillState, Steps, Together, WorkOrder,
};
use shared::{ProfessionEnum, Recipe};

use crate::action_processor::ActionProcessor;
use crate::database::tables::{Worker, load_kin, load_stories, load_workers};
use crate::networking::server::bridge::BridgeEvent;
use crate::population::{OpenDomain, open_domain};
use crate::work::{Post, best_of, failed, speed_of};

/// Events of a life sent to the player.
const EVENTS: i64 = 12;
const HOURS: f64 = 3600.0;
const DAYS: f64 = 86_400.0;

impl ActionProcessor {
    /// Send how these people are, or everyone of the player when nobody is named.
    pub async fn show_people(&self, player_id: u64, unit_ids: &[u64]) {
        match self.look_at_people(player_id, unit_ids).await {
            Ok(people) => self.bridge_sender.send(BridgeEvent::SendPeople { player_id, people }),
            Err(e) => tracing::error!("Failed to look at the people of player {player_id}: {e}"),
        }
    }

    /// Send what an order would give.
    pub async fn show_forecast(&self, player_id: u64, asked: RequestForecastMsg) {
        match self.forecast(player_id, asked).await {
            Ok(forecast) => {
                self.bridge_sender.send(BridgeEvent::SendForecast { player_id, forecast });
            }
            Err(e) => tracing::warn!("No forecast for player {player_id}: {e}"),
        }
    }

    /// Real seconds, with the factor of the development mode.
    fn seconds(&self, seconds: f64) -> u64 {
        (seconds / self.dev_config.speed_factor() as f64).ceil() as u64
    }

    async fn look_at_people(&self, player_id: u64, unit_ids: &[u64]) -> Result<PeopleMsg, String> {
        let catalogue = &self.game_state.people;
        let mut mine = self.db_tables.units.ids_of(player_id).await?;
        let everyone = unit_ids.is_empty();
        mine.retain(|id| everyone || unit_ids.contains(id));
        self.feel(&mine).await?;

        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let workers = load_workers(&mut db, catalogue, &mine).await.map_err(failed)?;
        let mut stories: HashMap<u64, Vec<Memory>> = HashMap::new();
        for (id, memory) in load_stories(&mut db, &mine, EVENTS).await.map_err(failed)? {
            stories.entry(id).or_default().push(memory);
        }
        let led: Option<(i64, i64)> = sqlx::query_as(
            "SELECT o.id, l.id FROM organizations.organizations o
             JOIN units.units l ON l.id = o.leader_unit_id
             WHERE l.player_id = $1 AND l.is_lord AND o.organization_type_id BETWEEN 1 AND 19
             ORDER BY o.id LIMIT 1",
        )
        .bind(player_id as i64)
        .fetch_optional(&mut *db)
        .await
        .map_err(failed)?;
        let mut open = match led {
            Some((domain, lord)) => {
                Some(open_domain(&mut db, catalogue, domain, lord as u64).await.map_err(failed)?)
            }
            None => None,
        };
        let families = match led.filter(|_| everyone) {
            Some((domain, lord)) => load_kin(&mut db, domain, lord).await.map_err(failed)?,
            None => Vec::new(),
        };
        drop(db);
        let stores = open.as_ref().map(|open| open.domain.stores.clone());
        if let Some(open) = &mut open {
            // The hour to come, without anyone leaving: how each need would be met now.
            open.domain.live(catalogue, 1, || 1.0);
        }

        let working: Vec<u64> = {
            let actions = self.active_actions.read().await;
            let works = actions.values().filter(|a| a.action_type.is_work() && a.is_active());
            works.flat_map(|a| a.unit_ids.iter().copied()).collect()
        };
        let people = workers
            .iter()
            .map(|one| {
                let story = stories.remove(&one.id).unwrap_or_default();
                let works = working.contains(&one.id);
                person_state(catalogue, one, works, open.as_ref(), story)
            })
            .collect();
        let domain = open.filter(|_| everyone).zip(stores).map(|(mut open, stores)| {
            // What there is now, not after the hour lived for the sake of the example.
            open.domain.stores = stores;
            self.domain_state(&open)
        });
        Ok(PeopleMsg { people, domain, families })
    }

    fn domain_state(&self, open: &OpenDomain) -> DomainState {
        let catalogue = &self.game_state.people;
        let domain = &open.domain;
        let rank = domain.home.rank;
        let crowd = f64::from(domain.inhabitants);
        let everyone = domain.notables.iter().map(|one| (one, 1.0)).chain([(&domain.crowd, crowd)]);
        let mut average = Satisfaction::default();
        for need in Need::ALL {
            let had = everyone.clone().filter_map(|(one, n)| Some((one.satisfaction.get(need)?, n)));
            let (sum, count) = had.fold((0.0, 0.0), |(sum, count), (one, n)| (sum + one * n, count + n));
            if count > 0.0 {
                average.set(need, sum / count);
            }
        }
        let points =
            happiness_causes(&catalogue.needs, &average, rank, false, Character::default(), domain.meal);
        let needs = catalogue.needs.iter().map(|rule| {
            let need = rule.need;
            let daily = domain.daily(need);
            let parts = domain.stores.parts(catalogue, need);
            // Over as many days as possible, for a garment lasts a month.
            let days = (parts / daily.max(1e-9)).floor().clamp(1.0, 30.0);
            let mut stores = domain.stores.clone();
            stores.used.clear();
            stores.take(catalogue, need, daily * days);
            let mut items: Vec<(i32, f64)> =
                stores.used.iter().map(|(&item, &count)| (item, count as f64 / days)).collect();
            items.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let of_need = |cause: &&Cause| cause.why == Why::Need(need);
            NeedState {
                need,
                expected: rule.expected_from <= rank,
                daily,
                items,
                lasts: (daily > 0.0).then(|| self.seconds(parts / daily * DAYS)),
                satisfaction: average.get(need),
                happiness: points.iter().find(of_need).map_or(0.0, |cause| cause.value),
            }
        });
        let lords = domain.notables.iter().filter(|one| one.lord).count() as i32;
        DomainState {
            people: domain.notables.len() as i32 - lords + domain.inhabitants,
            beds: domain.home.beds.iter().map(|bed| bed.0).sum(),
            needs: needs.collect(),
        }
    }

    // ---------- What an order would give ----------

    async fn forecast(
        &self,
        player_id: u64,
        asked: RequestForecastMsg,
    ) -> Result<ForecastMsg, String> {
        let catalogue = &self.game_state.people;
        let mine = self.db_tables.units.ids_of(player_id).await?;
        let mut there = self.db_tables.units.ids_on_cell(&asked.cell).await?;
        there.retain(|id| mine.contains(id));
        if matches!(asked.order, WorkOrder::Train(_)) {
            there.retain(|id| asked.unit_ids.contains(id));
        }
        self.feel(&there).await?;
        let mut db = self.db_tables.pool.acquire().await.map_err(failed)?;
        let workers = load_workers(&mut db, catalogue, &there).await.map_err(failed)?;
        drop(db);

        // The skill, the time for a speed of 1, and the threshold and material when it is made
        // of something.
        let (skill, seconds, made) = match asked.order {
            WorkOrder::Craft { recipe, quantity } => {
                let recipe = self.recipe(recipe)?;
                let seconds = f64::from(recipe.craft_duration_seconds) * f64::from(quantity);
                let material = self.material_of(player_id, recipe).await?;
                let threshold = f64::from(recipe.required_skill_level);
                (self.skill(recipe.required_skill_id)?, seconds, Some((threshold, material)))
            }
            WorkOrder::Harvest(resource) => {
                let yields = self.game_state.harvest_yields_for(resource.to_id());
                let first = yields.first().ok_or("nothing to gather")?;
                let material = 50.0 * f64::from(first.quality_min + first.quality_max);
                (self.skill(first.skill_id)?, f64::from(first.duration_seconds), Some((0.0, material)))
            }
            WorkOrder::Train(trade) => {
                let skill = self.skill(catalogue.trade(trade.to_id()).main)?;
                (skill, settings::TRAINING_HOURS * HOURS, None)
            }
        };
        let trains = matches!(asked.order, WorkOrder::Train(_));
        let quality_of = |level: f64, one: &Worker| {
            let (threshold, material) = made?;
            let character = one.around.character;
            let value = work_quality(level, threshold, material, character)?;
            Some(Explained::new(value, quality_causes(level, threshold, material, character)))
        };
        let each = workers
            .iter()
            .map(|one| {
                let alone = std::slice::from_ref(one);
                let level = one.knowledge(skill);
                // A lesson lasts the same for all.
                let speed = if trains { 1.0 } else { speed_of(alone, skill) };
                Outcome {
                    unit_id: one.id,
                    level,
                    able: made.is_none_or(|(threshold, _)| level >= threshold),
                    seconds: self.seconds(seconds / speed),
                    speed: explained_speed(one, skill),
                    quality: quality_of(level, one),
                    tired: one.condition.needs_rest(),
                    refusal: one.condition.refusal(one.around.character),
                }
            })
            .collect();
        let team: Vec<Worker> =
            workers.iter().filter(|one| asked.unit_ids.contains(&one.id)).cloned().collect();
        let best = best_of(&team, skill);
        let maker = team.iter().find(|one| one.knowledge(skill) == best);
        let able = made.is_none_or(|(threshold, _)| best >= threshold);
        let together = maker.filter(|_| able).map(|maker| Together {
            seconds: self.seconds(seconds / if trains { 1.0 } else { speed_of(&team, skill) }),
            quality: quality_of(best, maker).map(|quality| quality.value),
            refusal: 1.0
                - team
                    .iter()
                    .map(|one| 1.0 - one.condition.refusal(one.around.character))
                    .product::<f64>(),
        });
        let lesson = match (asked.order, team.as_slice()) {
            (WorkOrder::Train(trade), [pupil]) => {
                let post = Post { player_id, chunk_id: asked.chunk_id, cell: asked.cell };
                let master = self.find_master(post, pupil, skill).await?;
                Some(self.lesson(pupil, trade, skill, master.as_ref()))
            }
            _ => None,
        };
        Ok(ForecastMsg { asked, each, together, lesson })
    }

    /// Average quality of what a recipe would use, from 0 to 100.
    async fn material_of(&self, player_id: u64, recipe: &Recipe) -> Result<f64, String> {
        let items: Vec<i32> = recipe.ingredients.iter().map(|one| one.item_id).collect();
        if self.dev_config.skip_resource_check() || items.is_empty() {
            return Ok(settings::ORDINARY_QUALITY);
        }
        let known: Vec<(i32, f64)> = sqlx::query_as(
            "SELECT i.item_id, avg(i.quality)::float8 FROM resources.item_instances i
             JOIN units.units l ON l.id = i.owner_unit_id
             WHERE l.player_id = $1 AND l.is_lord AND i.item_id = ANY($2) GROUP BY i.item_id",
        )
        .bind(player_id as i64)
        .bind(&items)
        .fetch_all(&self.db_tables.pool)
        .await
        .map_err(failed)?;
        let known: HashMap<i32, f64> = known.into_iter().collect();
        let (mut sum, mut count) = (0.0, 0.0);
        for one in &recipe.ingredients {
            // What is missing is counted as ordinary.
            let quality = known.get(&one.item_id).map_or(settings::ORDINARY_QUALITY, |q| 100.0 * q);
            sum += quality * f64::from(one.quantity);
            count += f64::from(one.quantity);
        }
        Ok(sum / count)
    }

    fn lesson(
        &self,
        pupil: &Worker,
        trade: ProfessionEnum,
        skill: &Skill,
        master: Option<&Worker>,
    ) -> Lesson {
        let catalogue = &self.game_state.people;
        let learner = Learner {
            birth: pupil.birth,
            now: pupil.now(),
            trade: catalogue.trade(trade.to_id()),
            character: pupil.around.character,
        };
        let hours = hours_a_day(pupil.condition.happiness, &pupil.now(), &pupil.around);
        let steps = |master: Option<Master>| {
            let levels = [settings::COMPANION, settings::MASTER];
            let known = &pupil.known;
            let [companion, master] =
                days_to(catalogue, known, skill, &learner, pupil.age, hours, master, levels)
                    .map(|days| days.map(|days| self.seconds(days * DAYS)));
            Steps { companion, master }
        };
        Lesson {
            level: pupil.knowledge(skill),
            cap: cap(skill, &pupil.birth),
            master: master.map(|one| (one.name.clone(), one.birth.presence)),
            taught: master.map(|one| {
                steps(Some(Master {
                    presence: one.birth.presence,
                    level: one.level(skill.id),
                    patient: one.around.character.has(Trait::Patient),
                }))
            }),
            alone: steps(None),
        }
    }
}

/// In percent of an ordinary craftsman, alone.
fn explained_speed(one: &Worker, skill: &Skill) -> Explained {
    let (level, tool) = (one.knowledge(skill), settings::ORDINARY_QUALITY);
    let (condition, character) = (&one.condition, one.around.character);
    let speed = speed_at_work(level, tool, condition, character, false, one.teaches);
    let causes = speed_causes(level, tool, condition, character, false, one.teaches);
    Explained::new(100.0 * speed, causes)
}

fn person_state(
    catalogue: &Catalogue,
    one: &Worker,
    works: bool,
    home: Option<&OpenDomain>,
    story: Vec<Memory>,
) -> PersonState {
    let mut skills: Vec<SkillState> = catalogue
        .skills
        .values()
        .map(|skill| SkillState {
            skill: skill.id,
            level: one.knowledge(skill) as f32,
            cap: cap(skill, &one.birth) as f32,
        })
        .collect();
    skills.sort_by_key(|state| state.skill);
    let best = skills.iter().max_by(|a, b| a.level.total_cmp(&b.level).then(b.skill.cmp(&a.skill)));
    let at_skill = catalogue.trade(one.profession.to_id()).main;
    let at_skill = at_skill.or(best.map(|best| best.skill)).unwrap_or_default();

    let at_home = home.and_then(|open| {
        let place = open.people.iter().position(|(id, _)| *id == one.id as i64)?;
        Some((&open.domain, &open.domain.notables[place]))
    });
    let (mut needs, mut lacking, mut aimed, mut happiness) = (vec![], vec![], None, vec![]);
    if let Some((domain, dweller)) = at_home {
        let had = &dweller.satisfaction;
        let rank = domain.home.rank;
        needs = Need::ALL.iter().filter_map(|&need| Some((need, had.get(need)?))).collect();
        lacking = lacks(&catalogue.needs, had, rank)
            .into_iter()
            .filter(|rule| had.get(rule.need).is_some_and(|had| had < settings::LACKING))
            .map(|rule| rule.need)
            .collect();
        let (settler, character) = (dweller.settler, dweller.character);
        happiness = happiness_causes(&catalogue.needs, had, rank, settler, character, domain.meal);
        let sum: f64 = happiness.iter().map(|cause| cause.value).sum();
        aimed = Some((100.0 + sum).clamp(0.0, 100.0));
    }
    let now = one.now();
    let condition = one.condition;
    PersonState {
        unit_id: one.id,
        age: one.age,
        stats: now,
        speed: match catalogue.skills.get(&at_skill) {
            Some(skill) => explained_speed(one, skill),
            None => Explained::default(),
        },
        at_skill,
        skills,
        traits: Trait::all().filter(|kind| one.around.character.has(*kind)).collect(),
        needs,
        lacks: lacking,
        happiness: Explained::new(condition.happiness, happiness),
        aimed,
        stress: Explained::new(
            condition.stress,
            stress_causes(&condition, works, &now, &one.around),
        ),
        works,
        fatigue: condition.fatigue,
        resting: condition.resting,
        story,
    }
}
