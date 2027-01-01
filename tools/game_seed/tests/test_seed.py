"""Tests for slug-based loader and validator."""

from pathlib import Path

from game_seed.loader import (
    BiomeTreeWeight,
    RecipeDef,
    RecipeIngredient,
    load_seed_data,
)
from game_seed.validators import validate_seed_data

DATA_DIR = Path(__file__).resolve().parent.parent / "data"


class TestLoadSeedData:
    """Test that shipped data files load with slug resolution."""

    def test_loads_without_error(self) -> None:
        data = load_seed_data(DATA_DIR)
        assert len(data.items) > 0
        assert len(data.recipes) > 0
        assert len(data.building_types) > 0
        assert len(data.translations) > 0

    def test_item_slugs_are_unique(self) -> None:
        data = load_seed_data(DATA_DIR)
        slugs = [item.slug for item in data.items]
        assert len(slugs) == len(set(slugs)), "Duplicate item slugs"

    def test_recipe_slugs_are_unique(self) -> None:
        data = load_seed_data(DATA_DIR)
        slugs = [r.slug for r in data.recipes]
        assert len(slugs) == len(set(slugs)), "Duplicate recipe slugs"

    def test_slug_resolution_items(self) -> None:
        data = load_seed_data(DATA_DIR)
        # ironSword should resolve item_type to weapon (id=5)
        sword = next((i for i in data.items if i.slug == "ironSword"), None)
        assert sword is not None
        assert sword.item_type_id == 5  # weapon
        assert sword.equipment_slot_id == 6  # mainHand

    def test_slug_resolution_recipes(self) -> None:
        data = load_seed_data(DATA_DIR)
        recipe = next(
            (r for r in data.recipes if r.slug == "forgeIronSword"), None
        )
        assert recipe is not None
        assert recipe.result_item_id == 30  # ironSword
        assert recipe.required_skill_id == 101  # smithing
        assert recipe.required_building_type_id == 240  # forge
        # Check ingredients resolved
        iron = next(
            (i for i in recipe.ingredients if i.item_id == 6), None
        )
        assert iron is not None  # ironIngot → id 6
        assert iron.quantity == 3

    def test_slug_resolution_buildings(self) -> None:
        data = load_seed_data(DATA_DIR)
        forge = next(
            (b for b in data.building_types if b.slug == "forge"), None
        )
        assert forge is not None
        assert forge.category_id == 3  # metal
        # Construction costs resolved
        wood_cost = next(
            (c for c in forge.construction_costs if c.item_id == 1), None
        )
        assert wood_cost is not None
        assert wood_cost.quantity == 10

    def test_slug_resolution_harvest(self) -> None:
        data = load_seed_data(DATA_DIR)
        wood_harvest = next(
            (h for h in data.harvest_yields if h.id == 1), None
        )
        assert wood_harvest is not None
        assert wood_harvest.resource_specific_type_id == 1  # wood
        assert wood_harvest.result_item_id == 1  # wood item
        assert wood_harvest.required_profession_id == 13  # lumberjack
        assert wood_harvest.required_tool_item_id == 21  # ironAxe

    def test_people(self) -> None:
        data = load_seed_data(DATA_DIR)
        assert len(data.skill_families) == 8
        assert len(data.skills) == 33
        assert sum(s.family_id is None for s in data.skills) == 5
        assert len(data.skill_links) == 46
        assert {t.profession_id for t in data.profession_skills} == {
            p.id for p in data.professions
        }
        # Every recipe asks for a skill of the wheel.
        wheel = {s.id for s in data.skills if s.family_id is not None}
        assert {r.required_skill_id for r in data.recipes} <= wheel

    def test_needs(self) -> None:
        data = load_seed_data(DATA_DIR)
        assert sum(n.weight for n in data.needs) == 100
        # Eleven kinds of food, three drinks, wood for heating, cloth and leather, then what the
        # fields give and people eat raw: twenty-one fruits and three vegetables.
        assert len(data.item_needs) == 41
        food = next(n.id for n in data.needs if n.slug == "food")
        assert all(bool(g.food_group) == (g.need_id == food) for g in data.item_needs)

    def test_crops(self) -> None:
        data = load_seed_data(DATA_DIR)
        assert sum(c.kind == "orchard" for c in data.crops) == 24
        assert len(data.crops) == 48
        clover = next(c for c in data.crops if c.slug == "clover")
        assert clover.item_id == 17  # hay
        assert clover.params["soil_cost"] == -10
        # An orchard bears the name of its tree.
        named = {t.entity_id for t in data.translations if t.entity_type == "crop"}
        assert named == {c.id for c in data.crops if c.kind != "orchard"}
        species = {t.id: t for t in data.tree_types}
        for crop in data.crops:
            if crop.kind == "orchard":
                tree = species[crop.params["tree_type_id"]]
                limits = (crop.params["temp_min"], crop.params["temp_max"])
                assert (tree.slug, tree.temp_min_c, tree.temp_max_c) == (crop.slug, *limits)

    def test_species(self) -> None:
        data = load_seed_data(DATA_DIR)
        assert len(data.species) == 13
        assert data.species_capacity.keys() == {s.slug for s in data.species}
        names = {t.value for t in data.translations if t.entity_type == "species"}
        assert {"Loup", "Wolf", "Cerf", "Red deer"} <= names
        wolf = next(s for s in data.species if s.slug == "wolf")
        wolf.params["biomes"]["Moon"] = 1
        assert validate_seed_data(data) == ["Species 'wolf': biome='Moon' unknown"]

    def test_traits(self) -> None:
        data = load_seed_data(DATA_DIR)
        kinds = [t.kind for t in data.traits]
        assert [kinds.count(k) for k in ("trait", "affliction", "virtue")] == [14, 8, 3]

    def test_encyclopedia(self) -> None:
        data = load_seed_data(DATA_DIR)
        told = {
            (t.entity_type, t.entity_id): t.value
            for t in data.translations
            if t.field == "summary" and t.language_id == 1
        }
        assert len(told) == 86
        assert {("skill", s.id) for s in data.skills} <= told.keys()
        assert {("profession", p.id) for p in data.professions} <= told.keys()

    def test_translations_resolved_to_ids(self) -> None:
        data = load_seed_data(DATA_DIR)
        wood_fr = next(
            (
                t
                for t in data.translations
                if t.entity_type == "item"
                and t.entity_id == 1  # wood → id 1
                and t.language_id == 1  # fr
                and t.field == "name"
            ),
            None,
        )
        assert wood_fr is not None
        assert wood_fr.value == "Bois"

    def test_stat_modifiers_loaded(self) -> None:
        data = load_seed_data(DATA_DIR)
        pickaxe = next((i for i in data.items if i.slug == "ironPickaxe"), None)
        assert pickaxe is not None
        assert any(m.stat_name == "mining_bonus" for m in pickaxe.stat_modifiers)


class TestValidation:
    def test_shipped_data_is_valid(self) -> None:
        data = load_seed_data(DATA_DIR)
        errors = validate_seed_data(data)
        assert errors == [], f"Validation errors: {errors}"

    def test_detects_missing_item_in_recipe(self) -> None:
        data = load_seed_data(DATA_DIR)
        data.recipes.append(
            RecipeDef(
                id=9999,
                slug="badRecipe",
                name="Bad Recipe",
                result_item_id=99999,
                ingredients=[RecipeIngredient(item_id=88888, quantity=1)],
            )
        )
        errors = validate_seed_data(data)
        assert len(errors) >= 2

    def test_detects_duplicate_slugs(self) -> None:
        data = load_seed_data(DATA_DIR)
        data.items.append(data.items[0])
        errors = validate_seed_data(data)
        assert any("Duplicate" in e for e in errors)

    def test_detects_a_fruit_tree_growing_wild(self) -> None:
        data = load_seed_data(DATA_DIR)
        data.biome_tree_weights.append(BiomeTreeWeight(5, 101, 1.0))
        errors = validate_seed_data(data)
        assert any("id=101" in e for e in errors)


class TestTrees:
    def test_species(self) -> None:
        trees = load_seed_data(DATA_DIR).tree_types
        assert len(trees) == 58
        # The first three are older than this file.
        assert [(t.id, t.slug) for t in trees[:3]] == [
            (1, "cedar"),
            (2, "larch"),
            (3, "oak"),
        ]

    def test_names_are_translated(self) -> None:
        names = {
            (t.entity_id, t.language_id): t.value
            for t in load_seed_data(DATA_DIR).translations
            if t.entity_type == "tree_type"
        }
        assert len(names) == 2 * 58
        assert names[(1, 1)] == "Cèdre"
        assert names[(1, 2)] == "Cedar"

    def test_temperate_forest_has_its_trees(self) -> None:
        # Ymir's temperate forest is TropicalDeciduousForest (8) in the game: each species
        # of TemperateRainForest (9) must grow there too.
        weights = load_seed_data(DATA_DIR).biome_tree_weights
        grows = {b: {w.tree_type_id for w in weights if w.biome_id == b} for b in (8, 9)}
        assert grows[9] <= grows[8]
