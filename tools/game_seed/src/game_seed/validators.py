"""Validate referential integrity of seed data after slug resolution.

By the time data reaches this module, all slugs have been resolved
to numeric IDs by the loader. This validates that the IDs are
consistent across all entities.
"""

import logging
from collections.abc import Hashable, Sequence

from game_seed.loader import SeedData

logger = logging.getLogger(__name__)

WEAR_CLASSES = {"tool", "clothing", "weapon", "shield", "armor", "furniture", "saddlery"}
WEAR_MATERIALS = {"wood", "copper", "bronze", "iron", "steel", "leather", "linen", "wool"}
KEEPING_GROUPS = {"grain", "legume", "viande", "poisson", "laitage"}
DIETS = {"leaves", "grass", "omnivore", "meat"}
CROP_KINDS = {"cereal", "fibre", "fine", "table", "fodder", "orchard"}
STATS = {"vigor", "dexterity", "perception", "mind", "will", "presence"}


def validate_seed_data(data: SeedData) -> list[str]:
    """Validate all cross-references in the resolved seed data.

    Returns:
        A list of human-readable error strings. Empty means valid.
    """
    errors: list[str] = []

    item_ids = {i.id for i in data.items}
    recipe_ids = {r.id for r in data.recipes}
    building_type_ids = {bt.id for bt in data.building_types}
    resource_cat_ids = {rc.id for rc in data.resource_categories}
    resource_spec_ids = {rs.id for rs in data.resource_specific_types}
    building_cat_ids = {bc.id for bc in data.building_categories}
    building_spec_ids = {bs.id for bs in data.building_specific_types}
    item_type_ids = {it.id for it in data.item_types}
    equipment_slot_ids = {es.id for es in data.equipment_slots}
    profession_ids = {p.id for p in data.professions}
    skill_ids = {s.id for s in data.skills}

    # Duplicate IDs
    _check_duplicates(errors, "items", [i.id for i in data.items])
    _check_duplicates(errors, "items (slugs)", [i.slug for i in data.items])
    _check_duplicates(errors, "recipes", [r.id for r in data.recipes])
    _check_duplicates(errors, "recipes (slugs)", [r.slug for r in data.recipes])
    _check_duplicates(errors, "building_types", [b.id for b in data.building_types])
    _check_duplicates(
        errors, "building_types (slugs)", [b.slug for b in data.building_types]
    )
    _check_duplicates(errors, "harvest_yields", [h.id for h in data.harvest_yields])

    _check_duplicates(errors, "skills", [s.id for s in data.skills])
    _check_duplicates(errors, "skills (slugs)", [s.slug for s in data.skills])
    _check_duplicates(errors, "skills (names)", [s.name for s in data.skills])
    _check_duplicates(
        errors, "skill_links", [(link.skill_a, link.skill_b) for link in data.skill_links]
    )
    for item in data.items:
        wear = (item.wear_class, item.wear_material)
        known = item.wear_class in WEAR_CLASSES and item.wear_material in WEAR_MATERIALS
        if wear != (None, None) and not known:
            errors.append(f"Item '{item.slug}': wear={wear!r}")
        if item.keeps_as is not None and item.keeps_as not in KEEPING_GROUPS:
            errors.append(f"Item '{item.slug}': keeps_as={item.keeps_as!r}")
        if item.is_perishable != (0 < item.base_decay_rate_per_day <= 1):
            errors.append(f"Item '{item.slug}': decay={item.base_decay_rate_per_day!r}")
    for skill in data.skills:
        if not set(skill.stats) <= STATS or len(skill.stats) not in (2, 3):
            errors.append(f"Skill '{skill.slug}': stats={skill.stats!r}")
    for link in data.skill_links:
        if link.strength not in ("strong", "medium", "weak"):
            errors.append(f"Skill link {link.skill_a}-{link.skill_b}: {link.strength!r}")
        if link.skill_a == link.skill_b:
            errors.append(f"Skill {link.skill_a} is linked to itself")

    _check_duplicates(errors, "needs", [n.id for n in data.needs])
    _check_duplicates(
        errors, "item_needs", [(g.item_id, g.need_id) for g in data.item_needs]
    )
    for good in data.item_needs:
        if good.amount <= 0:
            errors.append(f"Item {good.item_id}: amount={good.amount} for a need")

    _check_duplicates(errors, "traits", [t.id for t in data.traits])
    _check_duplicates(errors, "traits (slugs)", [t.slug for t in data.traits])
    for t in data.traits:
        if t.kind not in ("trait", "affliction", "virtue"):
            errors.append(f"Trait '{t.slug}': kind={t.kind!r}")
        if (t.kind == "affliction") != (t.cure_need_id is not None):
            errors.append(f"Trait '{t.slug}': only an affliction has a cure, always")

    _check_duplicates(errors, "tree_types", [t.id for t in data.tree_types])
    _check_duplicates(errors, "tree_types (slugs)", [t.slug for t in data.tree_types])
    _check_duplicates(errors, "tree_types (names)", [t.name for t in data.tree_types])
    _check_duplicates(
        errors,
        "biome_tree_weights",
        [(w.biome_id, w.tree_type_id) for w in data.biome_tree_weights],
    )

    # Trees
    for tree in data.tree_types:
        if tree.water not in ("any", "likes", "bank", "coast"):
            errors.append(f"Tree '{tree.slug}': water={tree.water!r} unknown")
        if tree.temp_min_c >= tree.temp_max_c:
            errors.append(f"Tree '{tree.slug}': temp_min_c is not below temp_max_c")
        if tree.height_m <= 0:
            errors.append(f"Tree '{tree.slug}': height_m={tree.height_m}")
    wild_ids = {t.id for t in data.tree_types if t.wild}
    weighted_ids = {w.tree_type_id for w in data.biome_tree_weights}
    for tree_id in sorted(wild_ids ^ weighted_ids):
        errors.append(f"Tree id={tree_id}: wild without a biome, or in one but not wild")
    for w in data.biome_tree_weights:
        if w.weight <= 0:
            errors.append(f"Tree id={w.tree_type_id}: weight={w.weight}")

    # Crops and orchards
    _check_duplicates(errors, "crops", [c.id for c in data.crops])
    _check_duplicates(errors, "crops (slugs)", [c.slug for c in data.crops])
    orchard_ids = {t.id for t in data.tree_types if t.orchard}
    for crop in data.crops:
        if crop.id <= 0:
            errors.append(f"Crop '{crop.slug}': id={crop.id}, but 0 is a rest")
        if crop.kind not in CROP_KINDS:
            errors.append(f"Crop '{crop.slug}': kind={crop.kind!r} unknown")
        if crop.kind == "orchard" and crop.params["tree_type_id"] not in orchard_ids:
            errors.append(f"Orchard '{crop.slug}': its species has no fruit")

    # Wild animals
    _check_duplicates(errors, "species", [s.id for s in data.species])
    _check_duplicates(errors, "species (slugs)", [s.slug for s in data.species])
    biomes = {b.name for b in data.biome_types}
    for species in data.species:
        if species.slug not in data.species_capacity:
            errors.append(f"Species '{species.slug}': no capacity in the settings")
        if species.params["diet"] not in DIETS:
            errors.append(f"Species '{species.slug}': diet unknown")
        for biome in species.params["biomes"].keys() - biomes:
            errors.append(f"Species '{species.slug}': biome={biome!r} unknown")
        if species.params["temp_min_c"] >= species.params["temp_max_c"]:
            errors.append(f"Species '{species.slug}': temp_min_c is not below temp_max_c")

    # Items
    for item in data.items:
        if item_type_ids and item.item_type_id not in item_type_ids:
            errors.append(
                f"Item '{item.slug}': item_type_id={item.item_type_id} unknown"
            )
        if item.category_id is not None and resource_cat_ids:
            if item.category_id not in resource_cat_ids:
                errors.append(
                    f"Item '{item.slug}': category_id={item.category_id} unknown"
                )
        if item.equipment_slot_id is not None and equipment_slot_ids:
            if item.equipment_slot_id not in equipment_slot_ids:
                errors.append(
                    f"Item '{item.slug}': "
                    f"equipment_slot_id={item.equipment_slot_id} unknown"
                )

    # Recipes
    for recipe in data.recipes:
        if recipe.result_item_id not in item_ids:
            errors.append(
                f"Recipe '{recipe.slug}': result_item_id={recipe.result_item_id} "
                f"not in items"
            )
        if recipe.required_skill_id is not None:
            if skill_ids and recipe.required_skill_id not in skill_ids:
                errors.append(
                    f"Recipe '{recipe.slug}': "
                    f"required_skill_id={recipe.required_skill_id} unknown"
                )
        if recipe.required_building_type_id is not None:
            if recipe.required_building_type_id not in building_type_ids:
                errors.append(
                    f"Recipe '{recipe.slug}': "
                    f"required_building_type_id="
                    f"{recipe.required_building_type_id} unknown"
                )
        for ing in recipe.ingredients:
            if ing.item_id not in item_ids:
                errors.append(
                    f"Recipe '{recipe.slug}': "
                    f"ingredient item_id={ing.item_id} not in items"
                )
            if ing.quantity <= 0:
                errors.append(
                    f"Recipe '{recipe.slug}': "
                    f"ingredient item_id={ing.item_id} quantity={ing.quantity}"
                )

    # Buildings
    for bt in data.building_types:
        if building_cat_ids and bt.category_id not in building_cat_ids:
            errors.append(
                f"BuildingType '{bt.slug}': "
                f"category_id={bt.category_id} unknown"
            )
        if building_spec_ids and bt.specific_type_id not in building_spec_ids:
            errors.append(
                f"BuildingType '{bt.slug}': "
                f"specific_type_id={bt.specific_type_id} unknown"
            )
        for cost in bt.construction_costs:
            if cost.item_id not in item_ids:
                errors.append(
                    f"BuildingType '{bt.slug}': "
                    f"construction cost item_id={cost.item_id} not in items"
                )

    # Harvest yields
    for hy in data.harvest_yields:
        if resource_spec_ids:
            if hy.resource_specific_type_id not in resource_spec_ids:
                errors.append(
                    f"HarvestYield id={hy.id}: "
                    f"resource_specific_type_id="
                    f"{hy.resource_specific_type_id} unknown"
                )
        if hy.result_item_id not in item_ids:
            errors.append(
                f"HarvestYield id={hy.id}: "
                f"result_item_id={hy.result_item_id} not in items"
            )
        if hy.required_profession_id is not None:
            if profession_ids and hy.required_profession_id not in profession_ids:
                errors.append(
                    f"HarvestYield id={hy.id}: "
                    f"required_profession_id={hy.required_profession_id} unknown"
                )
        if hy.skill_id not in skill_ids:
            errors.append(f"HarvestYield id={hy.id}: skill_id={hy.skill_id} unknown")
        if hy.required_tool_item_id is not None:
            if hy.required_tool_item_id not in item_ids:
                errors.append(
                    f"HarvestYield id={hy.id}: "
                    f"required_tool_item_id={hy.required_tool_item_id} "
                    f"not in items"
                )

    # Translations (already resolved to IDs)
    entity_id_sets = {
        "item": item_ids,
        "recipe": recipe_ids,
        "building_type": building_type_ids,
        "profession": profession_ids,
        "skill": skill_ids,
        "tree_type": {t.id for t in data.tree_types},
        "resource_category": {c.id for c in data.resource_categories},
    }
    for t in data.translations:
        id_set = entity_id_sets.get(t.entity_type)
        if id_set is not None and t.entity_id not in id_set:
            errors.append(
                f"Translation {t.entity_type}:{t.entity_id}.{t.field} "
                f"(lang={t.language_id}): entity_id not found"
            )

    if errors:
        logger.error("Found %d validation error(s)", len(errors))
    else:
        logger.debug("All cross-references valid")

    return errors


def _check_duplicates(
    errors: list[str], name: str, values: Sequence[Hashable]
) -> None:
    seen: set[Hashable] = set()
    for val in values:
        if val in seen:
            errors.append(f"Duplicate {val!r} in {name}")
        seen.add(val)
