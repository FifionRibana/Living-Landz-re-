//! What people have on them: `units.unit_equipment`. The objects stay among the goods of the
//! lord, who lends them. To be called in a transaction that holds these goods.

use shared::EquipmentSlotEnum;
use shared::goods::Tool;
use sqlx::{FromRow, PgConnection};

const TOOL: &str = "SELECT x.id, x.item_id, x.quality, x.condition, e.unit_id AS holder,
        coalesce(e.chosen, false) AS chosen, u.working_on_action_id IS NOT NULL AS busy
    FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
    LEFT JOIN units.unit_equipment e ON e.item_instance_id = x.id
    LEFT JOIN units.units u ON u.id = e.unit_id
    WHERE i.wear_class = 'tool'";

#[derive(FromRow)]
struct Row {
    id: i64,
    item_id: i32,
    quality: f32,
    condition: f32,
    holder: Option<i64>,
    chosen: bool,
    busy: bool,
}

impl From<Row> for Tool {
    fn from(row: Row) -> Self {
        Self {
            id: row.id as u64,
            item: row.item_id,
            quality: row.quality.into(),
            condition: row.condition.into(),
            holder: row.holder.map(|id| id as u64),
            chosen: row.chosen,
            busy: row.busy,
        }
    }
}

/// All the tools of a kind that a lord has, in someone's hand or not.
pub async fn tools(db: &mut PgConnection, lord: u64, item: i32) -> Result<Vec<Tool>, sqlx::Error> {
    let rows: Vec<Row> =
        sqlx::query_as(&format!("{TOOL} AND x.owner_unit_id = $1 AND x.item_id = $2 ORDER BY x.id"))
            .bind(lord as i64)
            .bind(item)
            .fetch_all(db)
            .await?;
    Ok(rows.into_iter().map(Tool::from).collect())
}

/// The tools these people have in hand.
pub async fn tools_in_hand(db: &mut PgConnection, ids: &[i64]) -> Result<Vec<Tool>, sqlx::Error> {
    let rows: Vec<Row> =
        sqlx::query_as(&format!("{TOOL} AND e.unit_id = ANY($1) AND e.equipment_slot_id = $2"))
            .bind(ids)
            .bind(EquipmentSlotEnum::MainHand.to_id())
            .fetch_all(db)
            .await?;
    Ok(rows.into_iter().map(Tool::from).collect())
}

/// Give an object to someone, whoever had it. What they had there goes back to the goods.
/// `chosen`: by the player.
pub async fn equip(
    db: &mut PgConnection,
    unit: u64,
    slot: EquipmentSlotEnum,
    instance: Option<u64>,
    chosen: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM units.unit_equipment
         WHERE (unit_id = $1 AND equipment_slot_id = $2) OR item_instance_id = $3",
    )
    .bind(unit as i64)
    .bind(slot.to_id())
    .bind(instance.map(|id| id as i64))
    .execute(&mut *db)
    .await?;
    if let Some(instance) = instance {
        sqlx::query(
            "INSERT INTO units.unit_equipment (unit_id, equipment_slot_id, item_instance_id, chosen)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(unit as i64)
        .bind(slot.to_id())
        .bind(instance as i64)
        .bind(chosen)
        .execute(db)
        .await?;
    }
    Ok(())
}
