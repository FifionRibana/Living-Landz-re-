//! The goods of a domain go bad with time, wherever its lord is. There is no transport yet: each
//! good is where it keeps best, in a building of the domain, or else outside.

use shared::goods::{Pile, best_place, keep, manure, seasoned_days};
use shared::grid::GridCell;
use shared::people::settings::{CATCH_UP_DAYS, ORDINARY_QUALITY};
use shared::BuildingTypeEnum;
use sqlx::PgConnection;

use crate::action_processor::ActionProcessor;
use crate::database::tables::{Goods, Place, spoil, transfer};
use crate::upkeep::{MILD, day_of_year};

const MANURE: &str = "manure";

impl ActionProcessor {
    /// Bring the freshness of what a lord has up to date. True when some of it has rotted. To be
    /// called in a transaction.
    pub(crate) async fn keep_goods(
        &self,
        db: &mut PgConnection,
        lord: u64,
    ) -> Result<bool, sqlx::Error> {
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
        let Some((domain, q, r)) = home else { return Ok(false) };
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
        let mean = self.world.temperature_at(center).map_or(MILD, f64::from);
        let (today, speed) = (day_of_year(), self.dev_config.speed_factor() as f64);
        let rotten = spoil(db, Place::Person(lord), |goods| {
            // As for the people and the buildings, a long stop of the server is forgiven.
            let days = goods.days.min(CATCH_UP_DAYS / speed);
            let place = best_place(&buildings, goods.keeps_as.as_deref());
            keep(goods.freshness, goods.per_day, place, seasoned_days(mean, today, days) * speed)
        })
        .await?;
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
