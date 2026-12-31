//! The goods of a domain go bad with time, wherever its lord is. There is no transport yet: each
//! good is where it keeps best, in a building of the domain, or else outside.

use shared::goods::{Pile, best_place, days_left, day_of_year, keep, manure, seasoned_days};
use shared::grid::GridCell;
use shared::people::settings::{CATCH_UP_DAYS, ORDINARY_QUALITY};
use shared::{BuildingTypeEnum, ItemDefinition};
use sqlx::PgConnection;

use crate::action_processor::ActionProcessor;
use crate::database::tables::{Goods, Perishable, Place, hold, spoil, stores, transfer};

const MANURE: &str = "manure";

/// How the goods of a lord are kept.
pub(crate) struct Keeping {
    /// The buildings of the domain, and their condition.
    buildings: Vec<(BuildingTypeEnum, f64)>,
    /// The mean temperature of the year, in °C, and the day of the year.
    mean: f64,
    today: f64,
    speed: f64,
}

impl Keeping {
    fn left(&self, goods: &Perishable) -> f64 {
        // As for the people and the buildings, a long stop of the server is forgiven.
        let days = seasoned_days(self.mean, self.today, goods.days.min(CATCH_UP_DAYS / self.speed));
        let place = best_place(&self.buildings, goods.keeps_as.as_deref());
        keep(goods.freshness, goods.per_day, place, days * self.speed)
    }

    /// The days before a good is rotten, if it goes bad.
    pub(crate) fn days_left(&self, item: &ItemDefinition, freshness: f64) -> Option<f64> {
        let place = best_place(&self.buildings, item.keeps_as.as_deref());
        let per_day = f64::from(item.base_decay_rate_per_day) * self.speed;
        item.is_perishable.then(|| days_left(freshness, per_day, place, self.mean, self.today))
    }
}

impl ActionProcessor {
    /// Where and how the goods of someone are kept.
    pub(crate) async fn keeping(
        &self,
        db: &mut PgConnection,
        lord: u64,
    ) -> Result<Option<Keeping>, sqlx::Error> {
        // Without a domain, the goods are where the lord is.
        let home: Option<(Option<i64>, i32, i32)> = sqlx::query_as(
            "SELECT o.id, coalesce(o.headquarters_cell_q, u.current_cell_q, 0),
                    coalesce(o.headquarters_cell_r, u.current_cell_r, 0)
             FROM units.units u LEFT JOIN organizations.organizations o
                 ON o.leader_unit_id = u.id AND o.organization_type_id BETWEEN 1 AND 19
             WHERE u.id = $1 ORDER BY o.id LIMIT 1",
        )
        .bind(lord as i64)
        .fetch_optional(&mut *db)
        .await?;
        let Some((domain, q, r)) = home else { return Ok(None) };
        let buildings: Vec<(i32, f64)> = sqlx::query_as(
            "SELECT b.building_type_id, b.condition::float8 FROM buildings.buildings_base b
             JOIN organizations.territory_cells t ON t.cell_q = b.cell_q AND t.cell_r = b.cell_r
             WHERE t.organization_id = $1 AND b.is_built",
        )
        .bind(domain)
        .fetch_all(&mut *db)
        .await?;
        let buildings: Vec<_> = buildings
            .into_iter()
            .filter_map(|(kind, state)| Some((BuildingTypeEnum::from_id(kind as i16)?, state)))
            .collect();

        let center = self.grid_config.layout.hex_to_world_pos(GridCell { q, r }.to_hex());
        let mean = self.world.mean_at(center);
        let speed = self.dev_config.speed_factor() as f64;
        Ok(Some(Keeping { buildings, mean, today: day_of_year(), speed }))
    }

    /// Bring the freshness of what a lord has, in their farms too, up to date. True when some of it has rotted. To be
    /// called in a transaction.
    pub(crate) async fn keep_goods(
        &self,
        db: &mut PgConnection,
        lord: u64,
        keeping: &Keeping,
    ) -> Result<bool, sqlx::Error> {
        hold(db, &[Place::Person(lord)]).await?;
        let mut rotten = 0;
        for place in stores(db, lord).await? {
            rotten += spoil(db, place, |goods| keeping.left(goods)).await?;
        }
        let made = manure(rotten, rand::random());
        let mut items = self.game_state.item_definitions.iter();
        if made > 0 && let Some(item) = items.find(|item| item.slug == MANURE) {
            let pile = Pile::fresh(made, ORDINARY_QUALITY);
            let goods = Goods::New { item: item.id, pile, made: None };
            transfer(db, goods, Some(Place::Person(lord))).await?;
        }
        Ok(rotten > 0)
    }
}
