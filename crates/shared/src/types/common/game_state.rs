use bevy::prelude::*;
use sqlx::{PgPool, Row};
use std::collections::HashMap;

use crate::farming::{Crop, Farming, Orchard};
use crate::people::{Catalogue, Good, Link, Need, NeedRule, Skill, Stat, Trade, Trait, TraitRule};
use crate::wildlife::Species;
use crate::{
    BuildingCategory, BuildingSpecificType, BuildingType, ConstructionCost, HarvestYield,
    ItemDefinition, Recipe, RecipeIngredient, ResourceCategory, ResourceSpecificType, ResourceType,
    TranslationKey, TreeSpecies,
};

#[derive(Resource)]
pub struct GameState {
    pub pool: PgPool,

    // Lookup table cache
    pub building_categories: Vec<BuildingCategory>,
    pub building_specific_types: Vec<BuildingSpecificType>,
    pub resource_categories: Vec<ResourceCategory>,
    pub resource_specific_types: Vec<ResourceSpecificType>,

    // Principal cache
    pub building_types: Vec<BuildingType>,
    pub resource_types: Vec<ResourceType>,

    pub tree_species: Vec<TreeSpecies>,
    pub farming: Farming,
    /// The wild animals. The numbers of a zone follow this order.
    pub species: Vec<Species>,
    /// Which species grow in a biome, and how much: biome id → (species id, weight).
    pub biome_tree_weights: HashMap<i16, Vec<(i16, f32)>>,
    /// The skills and the trades.
    pub people: Catalogue,

    // Economic cache
    pub item_definitions: Vec<ItemDefinition>,
    pub recipes: Vec<Recipe>,
    pub construction_costs: HashMap<i32, Vec<ConstructionCost>>,
    pub harvest_yields: Vec<HarvestYield>,
    pub translations: HashMap<TranslationKey, String>,
}

impl GameState {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            building_categories: Vec::new(),
            building_specific_types: Vec::new(),
            resource_categories: Vec::new(),
            resource_specific_types: Vec::new(),
            building_types: Vec::new(),
            resource_types: Vec::new(),
            tree_species: Vec::new(),
            farming: Farming::default(),
            species: Vec::new(),
            biome_tree_weights: HashMap::new(),
            people: Catalogue::default(),
            item_definitions: Vec::new(),
            recipes: Vec::new(),
            construction_costs: HashMap::new(),
            harvest_yields: Vec::new(),
            translations: HashMap::new(),
        }
    }

    // ============ INITIALIZATION ============

    pub async fn initialize_caches(&mut self) -> Result<(), sqlx::Error> {
        self.building_categories = sqlx::query_as::<_, BuildingCategory>(
            "SELECT * FROM buildings.building_categories ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?;

        self.building_specific_types = sqlx::query_as::<_, BuildingSpecificType>(
            "SELECT * FROM buildings.building_specific_types WHERE archived = FALSE ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?;

        self.resource_categories = sqlx::query_as::<_, ResourceCategory>(
            "SELECT * FROM resources.resource_categories ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?;

        self.resource_specific_types = sqlx::query_as::<_, ResourceSpecificType>(
            "SELECT * FROM resources.resource_specific_types WHERE archived = FALSE ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?;

        // Charger les caches principaux
        self.building_types = sqlx::query_as::<_, BuildingType>(
            r#"
            SELECT
                id,
                name,
                category_id,
                specific_type_id,
                description,
                construction_duration_seconds,
                archived
            FROM buildings.building_types
            WHERE archived = FALSE
            ORDER BY name
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        self.resource_types = sqlx::query_as::<_, ResourceType>(
            r#"
            SELECT 
                id,
                name,
                category_id,
                specific_type_id,
                description,
                archived
            FROM resources.resource_types
            WHERE archived = FALSE
            ORDER BY name
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        // --- Tree species ---
        self.tree_species = sqlx::query_as::<_, TreeSpecies>(
            "SELECT id, slug, height_m, evergreen, wild, orchard, temp_min_c, temp_max_c, water
             FROM buildings.tree_types WHERE archived = FALSE ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;

        self.biome_tree_weights.clear();
        let weights: Vec<(i16, i16, f32)> = sqlx::query_as(
            "SELECT biome_id, tree_type_id, weight FROM buildings.biome_tree_weights ORDER BY 1, 2",
        )
        .fetch_all(&self.pool)
        .await?;
        for (biome, species, weight) in weights {
            self.biome_tree_weights.entry(biome).or_default().push((species, weight));
        }

        // --- Crops and orchards ---
        self.farming = Farming::default();
        let plants: Vec<(i16, String, String, i32, String)> = sqlx::query_as(
            "SELECT id, slug, kind, item_id, params::text FROM farming.crops
             WHERE archived = FALSE ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;
        let unread = |e| sqlx::Error::Decode(Box::new(e));
        for (id, slug, kind, item, params) in plants {
            if kind == "orchard" {
                let params = serde_json::from_str(&params).map_err(unread)?;
                self.farming.orchards.push(Orchard { id, slug, item, params });
            } else {
                let kind = serde_json::from_value(kind.into()).map_err(unread)?;
                let params = serde_json::from_str(&params).map_err(unread)?;
                self.farming.crops.push(Crop { id, slug, kind, item, params });
            }
        }

        // --- Wild animals ---
        let species: Vec<(i16, String, String)> = sqlx::query_as(
            "SELECT id, slug, params::text FROM wildlife.species WHERE archived = FALSE ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;
        self.species = species
            .into_iter()
            .map(|(id, slug, params)| {
                Ok(Species { id, slug, params: serde_json::from_str(&params).map_err(unread)? })
            })
            .collect::<Result<_, sqlx::Error>>()?;

        // --- Skills and trades ---
        let skills: Vec<(i16, String, Option<i16>, Option<i16>, Vec<String>)> = sqlx::query_as(
            "SELECT id, slug, family_id, base_skill_id, stats FROM units.skills
             WHERE archived = FALSE ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;
        let links: Vec<(i16, i16, String)> =
            sqlx::query_as("SELECT skill_a, skill_b, strength FROM units.skill_links")
                .fetch_all(&self.pool)
                .await?;
        let trades: Vec<(i16, Option<i16>, Option<i16>)> =
            sqlx::query_as("SELECT id, main_skill_id, second_skill_id FROM units.professions")
                .fetch_all(&self.pool)
                .await?;
        self.people = Catalogue::new(
            skills.into_iter().map(|(id, slug, family, base, stats)| Skill {
                id,
                slug,
                family,
                stats: stats.iter().filter_map(|slug| Stat::from_slug(slug)).collect(),
                base,
            }),
            links
                .into_iter()
                .filter_map(|(a, b, strength)| Some((a, b, Link::from_slug(&strength)?))),
            trades.into_iter().map(|(id, main, second)| (id, Trade { main, second })),
        );

        // --- Needs, and what fills them ---
        let needs: Vec<(i16, String, i16, i16)> =
            sqlx::query_as("SELECT id, slug, weight, expected_from FROM units.needs ORDER BY id")
                .fetch_all(&self.pool)
                .await?;
        self.people.needs = needs
            .into_iter()
            .filter_map(|(id, slug, weight, expected_from)| {
                let need = Need::from_slug(&slug)?;
                Some(NeedRule { id, need, weight: weight.into(), expected_from })
            })
            .collect();
        let goods: Vec<(i32, String, f64, String)> = sqlx::query_as(
            "SELECT g.item_id, n.slug, g.amount, g.food_group
             FROM resources.item_needs g JOIN units.needs n ON n.id = g.need_id
             ORDER BY g.item_id, n.id",
        )
        .fetch_all(&self.pool)
        .await?;
        self.people.goods = goods
            .into_iter()
            .filter_map(|(item, need, parts, group)| {
                Some(Good { item, need: Need::from_slug(&need)?, parts, group })
            })
            .collect();

        // --- Traits, afflictions and virtues ---
        let traits: Vec<(i16, String, Option<String>)> = sqlx::query_as(
            "SELECT t.id, t.slug, n.slug FROM units.traits t
             LEFT JOIN units.needs n ON n.id = t.cure_need_id ORDER BY t.id",
        )
        .fetch_all(&self.pool)
        .await?;
        self.people.traits = traits
            .into_iter()
            .filter_map(|(id, slug, cure)| {
                let cure = cure.and_then(|slug| Need::from_slug(&slug));
                Some(TraitRule { id, kind: Trait::from_slug(&slug)?, cure })
            })
            .collect();

        // --- Item definitions ---
        let item_rows = sqlx::query(
            r#"SELECT id, slug, name, item_type_id, category_id, weight_kg::float8 AS weight_kg,
                      volume_liters::float8 AS volume_liters, base_price, is_perishable,
                      base_decay_rate_per_day::float8 AS base_decay_rate_per_day,
                      is_equipable, equipment_slot_id, is_craftable, description, image_url,
                      wear_class IS NOT NULL AS wears, keeps_as
               FROM resources.items WHERE archived = FALSE ORDER BY id"#,
        )
        .fetch_all(&self.pool)
        .await?;

        self.item_definitions = item_rows
            .iter()
            .map(|row| {
                use crate::{EquipmentSlotEnum, ItemTypeEnum, ResourceCategoryEnum};
                ItemDefinition {
                    id: row.get("id"),
                    slug: row.get("slug"),
                    name: row.get("name"),
                    item_type: ItemTypeEnum::from_id(row.get("item_type_id"))
                        .unwrap_or(ItemTypeEnum::Unknown),
                    category: row
                        .get::<Option<i16>, _>("category_id")
                        .and_then(ResourceCategoryEnum::from_id),
                    weight_kg: row.get::<Option<f64>, _>("weight_kg").unwrap_or(0.0) as f32,
                    volume_liters: row.get::<Option<f64>, _>("volume_liters").unwrap_or(0.0) as f32,
                    base_price: row.get("base_price"),
                    is_perishable: row.get("is_perishable"),
                    base_decay_rate_per_day: row
                        .get::<Option<f64>, _>("base_decay_rate_per_day")
                        .unwrap_or(0.0) as f32,
                    keeps_as: row.get("keeps_as"),
                    is_equipable: row.get("is_equipable"),
                    equipment_slot: row
                        .get::<Option<i16>, _>("equipment_slot_id")
                        .and_then(EquipmentSlotEnum::from_id),
                    wears: row.get("wears"),
                    is_craftable: row.get("is_craftable"),
                    description: row.get("description"),
                    image_url: row.get("image_url"),
                    stat_modifiers: std::collections::HashMap::new(),
                }
            })
            .collect();

        // --- Recipes with ingredients ---
        let recipe_rows = sqlx::query(
            r#"SELECT id, name, description, result_item_id, result_quantity,
                      required_skill_id, required_skill_level, craft_duration_seconds,
                      required_building_type_id
               FROM resources.recipes WHERE archived = FALSE ORDER BY id"#,
        )
        .fetch_all(&self.pool)
        .await?;

        self.recipes = Vec::new();
        for rrow in &recipe_rows {
            let recipe_id: i32 = rrow.get("id");
            let ingredient_rows = sqlx::query(
                "SELECT item_id, quantity FROM resources.recipe_ingredients WHERE recipe_id = $1",
            )
            .bind(recipe_id)
            .fetch_all(&self.pool)
            .await?;

            let ingredients: Vec<RecipeIngredient> = ingredient_rows
                .iter()
                .map(|ir| RecipeIngredient {
                    item_id: ir.get("item_id"),
                    quantity: ir.get("quantity"),
                })
                .collect();

            self.recipes.push(Recipe {
                id: recipe_id,
                name: rrow.get("name"),
                description: rrow.get("description"),
                result_item_id: rrow.get("result_item_id"),
                result_quantity: rrow.get("result_quantity"),
                required_skill_id: rrow.get("required_skill_id"),
                required_skill_level: rrow.get("required_skill_level"),
                craft_duration_seconds: rrow.get("craft_duration_seconds"),
                required_building_type_id: rrow.get("required_building_type_id"),
                ingredients,
            });
        }

        // --- Construction costs ---
        let cost_rows = sqlx::query(
            "SELECT building_type_id, item_id, quantity FROM buildings.construction_costs",
        )
        .fetch_all(&self.pool)
        .await?;

        self.construction_costs.clear();
        for crow in &cost_rows {
            let cost = ConstructionCost {
                building_type_id: crow.get("building_type_id"),
                item_id: crow.get("item_id"),
                quantity: crow.get("quantity"),
            };
            self.construction_costs
                .entry(cost.building_type_id)
                .or_default()
                .push(cost);
        }

        // --- Harvest yields ---
        let yield_rows = sqlx::query(
            r#"SELECT id, resource_specific_type_id, result_item_id, base_quantity,
                      quality_min::float8 AS quality_min,
                      quality_max::float8 AS quality_max, required_profession_id, skill_id,
                      required_tool_item_id, tool_bonus_quantity, duration_seconds
               FROM resources.harvest_yields"#,
        )
        .fetch_all(&self.pool)
        .await?;

        self.harvest_yields = yield_rows
            .iter()
            .map(|yr| HarvestYield {
                id: yr.get("id"),
                resource_specific_type_id: yr.get("resource_specific_type_id"),
                result_item_id: yr.get("result_item_id"),
                base_quantity: yr.get("base_quantity"),
                quality_min: yr.get::<f64, _>("quality_min") as f32,
                quality_max: yr.get::<f64, _>("quality_max") as f32,
                required_profession_id: yr.get("required_profession_id"),
                skill_id: yr.get("skill_id"),
                required_tool_item_id: yr.get("required_tool_item_id"),
                tool_bonus_quantity: yr.get::<Option<i32>, _>("tool_bonus_quantity").unwrap_or(0),
                duration_seconds: yr.get("duration_seconds"),
            })
            .collect();

        // --- Translations ---
        let translation_rows = sqlx::query(
            "SELECT entity_type, entity_id, language_id, field, value FROM game.translations",
        )
        .fetch_all(&self.pool)
        .await?;

        self.translations.clear();
        for trow in &translation_rows {
            let key = TranslationKey {
                entity_type: trow.get("entity_type"),
                entity_id: trow.get("entity_id"),
                language_id: trow.get("language_id"),
                field: trow.get("field"),
            };
            self.translations.insert(key, trow.get("value"));
        }

        Ok(())
    }

    // ============ ECONOMY HELPERS ============

    pub fn item(&self, id: i32) -> Option<&ItemDefinition> {
        self.item_definitions.iter().find(|item| item.id == id)
    }

    pub fn item_by_slug(&self, slug: &str) -> Option<&ItemDefinition> {
        self.item_definitions.iter().find(|item| item.slug == slug)
    }

    /// Translated name for an item
    pub fn item_name(&self, item_id: i32, lang_id: i16) -> String {
        self.get_translation("item", item_id, "name", lang_id)
            .unwrap_or_else(|| {
                self.item_definitions
                    .iter()
                    .find(|i| i.id == item_id)
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| format!("Item #{}", item_id))
            })
    }

    /// Translated name for a recipe
    pub fn recipe_name(&self, recipe_id: i32, lang_id: i16) -> String {
        self.get_translation("recipe", recipe_id, "name", lang_id)
            .unwrap_or_else(|| {
                self.recipes
                    .iter()
                    .find(|r| r.id == recipe_id)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| format!("Recipe #{}", recipe_id))
            })
    }

    /// Translated name for a building type
    pub fn building_type_name(&self, bt_id: i32, lang_id: i16) -> String {
        self.get_translation("building_type", bt_id, "name", lang_id)
            .unwrap_or_else(|| {
                self.building_types
                    .iter()
                    .find(|bt| bt.id == bt_id)
                    .map(|bt| bt.name.clone())
                    .unwrap_or_else(|| format!("Building #{}", bt_id))
            })
    }

    pub fn get_translation(
        &self,
        entity_type: &str,
        entity_id: i32,
        field: &str,
        lang_id: i16,
    ) -> Option<String> {
        let key = TranslationKey {
            entity_type: entity_type.to_string(),
            entity_id,
            language_id: lang_id,
            field: field.to_string(),
        };
        self.translations.get(&key).cloned()
    }

    /// Recipes for a specific building type
    pub fn recipes_for_building(&self, building_type_id: i16) -> Vec<&Recipe> {
        self.recipes
            .iter()
            .filter(|r| r.required_building_type_id == Some(building_type_id))
            .collect()
    }

    /// Construction costs for a building type
    pub fn building_costs(&self, building_type_id: i32) -> &[ConstructionCost] {
        self.construction_costs
            .get(&building_type_id)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Construction duration for a building type (in seconds).
    /// Returns 15 as default if not found.
    pub fn building_duration_seconds(&self, building_type_id: i32) -> i32 {
        self.building_types
            .iter()
            .find(|bt| bt.id == building_type_id)
            .map(|bt| bt.construction_duration_seconds)
            .unwrap_or(15)
    }

    /// Harvest yields for a resource type
    pub fn harvest_yields_for(&self, resource_type_id: i16) -> Vec<&HarvestYield> {
        self.harvest_yields
            .iter()
            .filter(|h| h.resource_specific_type_id == resource_type_id)
            .collect()
    }

    /// Recipe by numeric ID
    pub fn get_recipe(&self, recipe_id: i32) -> Option<&Recipe> {
        self.recipes.iter().find(|r| r.id == recipe_id)
    }

    /// Recipe by ID (string: try numeric first, then slug lookup via DB name)
    pub fn find_recipe(&self, recipe_id_str: &str) -> Option<&Recipe> {
        if let Ok(id) = recipe_id_str.parse::<i32>() {
            return self.get_recipe(id);
        }
        self.recipes
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(recipe_id_str))
    }

    /// Item definition by ID
    pub fn get_item_definition(&self, item_id: i32) -> Option<&ItemDefinition> {
        self.item_definitions.iter().find(|i| i.id == item_id)
    }

    // ============ BUILDING CATEGORIES ============

    pub fn get_building_category(&self, id: i16) -> Option<&BuildingCategory> {
        self.building_categories.iter().find(|bc| bc.id == id)
    }

    pub fn get_building_category_id(&self, name: &str) -> Option<i16> {
        self.building_categories
            .iter()
            .find(|bc| bc.name.eq_ignore_ascii_case(name))
            .map(|bc| bc.id)
    }

    // ============ BUILDING SPECIFIC TYPES ============

    pub fn get_building_specific_type(&self, id: i16) -> Option<&BuildingSpecificType> {
        self.building_specific_types.iter().find(|bst| bst.id == id)
    }

    pub fn get_building_specific_type_id(&self, name: &str) -> Option<i16> {
        self.building_specific_types
            .iter()
            .find(|bst| bst.name.eq_ignore_ascii_case(name))
            .map(|bst| bst.id)
    }

    // ============ BUILDING TYPES ============

    pub fn get_building_type(&self, id: i32) -> Option<&BuildingType> {
        self.building_types.iter().find(|bt| bt.id == id)
    }

    pub fn get_building_type_by_name(&self, name: &str) -> Option<&BuildingType> {
        self.building_types
            .iter()
            .find(|bt| bt.name.eq_ignore_ascii_case(name))
    }

    pub fn get_building_type_id(&self, name: &str) -> Option<i32> {
        self.get_building_type_by_name(name).map(|bt| bt.id)
    }

    pub fn get_buildings_by_category(&self, category_id: i16) -> Vec<&BuildingType> {
        self.building_types
            .iter()
            .filter(|bt| bt.category_id == category_id)
            .collect()
    }

    pub fn get_buildings_by_specific_type(&self, specific_type_id: i16) -> Vec<&BuildingType> {
        self.building_types
            .iter()
            .filter(|bt| bt.specific_type_id == specific_type_id)
            .collect()
    }

    // ============ RESOURCE CATEGORIES ============

    pub fn get_resource_category(&self, id: i16) -> Option<&ResourceCategory> {
        self.resource_categories.iter().find(|rc| rc.id == id)
    }

    pub fn get_resource_category_id(&self, name: &str) -> Option<i16> {
        self.resource_categories
            .iter()
            .find(|rc| rc.name.eq_ignore_ascii_case(name))
            .map(|rc| rc.id)
    }

    // ============ RESOURCE SPECIFIC TYPES ============

    pub fn get_resource_specific_type(&self, id: i16) -> Option<&ResourceSpecificType> {
        self.resource_specific_types.iter().find(|bst| bst.id == id)
    }

    pub fn get_resource_specific_type_id(&self, name: &str) -> Option<i16> {
        self.resource_specific_types
            .iter()
            .find(|bst| bst.name.eq_ignore_ascii_case(name))
            .map(|bst| bst.id)
    }

    // ============ RESOURCE TYPES ============

    pub fn get_resource_type(&self, id: i32) -> Option<&ResourceType> {
        self.resource_types.iter().find(|rt| rt.id == id)
    }

    pub fn get_resource_type_by_name(&self, name: &str) -> Option<&ResourceType> {
        self.resource_types
            .iter()
            .find(|rt| rt.name.eq_ignore_ascii_case(name))
    }

    pub fn get_resource_type_id(&self, name: &str) -> Option<i32> {
        self.get_resource_type_by_name(name).map(|rt| rt.id)
    }

    pub fn get_resources_by_category(&self, category_id: i16) -> Vec<&ResourceType> {
        self.resource_types
            .iter()
            .filter(|rt| rt.category_id == category_id)
            .collect()
    }

    pub fn get_resources_by_specific_type(&self, specific_type_id: i16) -> Vec<&ResourceType> {
        self.resource_types
            .iter()
            .filter(|rt| rt.specific_type_id == specific_type_id)
            .collect()
    }
}
