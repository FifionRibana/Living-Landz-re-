"""Load seed data from JSON files and resolve slug references to numeric IDs.

The JSON files use human-readable slugs (e.g. "ironSword", "blacksmith")
for all cross-references. This module resolves them to numeric IDs
before the data reaches the seeder or validator.

Loading order matters — lookups first, then items, then recipes/buildings
that reference items.
"""

import json
import logging
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

logger = logging.getLogger(__name__)

LANG_CODES: dict[str, int] = {
    "fr": 1,
    "en": 2,
    "de": 3,
    "es": 4,
    "it": 5,
}


# ── Slug resolver ────────────────────────────────────────────


class SlugResolver:
    """Builds and queries slug → numeric ID maps by namespace.

    Each namespace (e.g. "item", "building_type", "skill") maintains
    its own independent slug → id mapping.
    """

    def __init__(self) -> None:
        self._maps: dict[str, dict[str, int]] = {}

    def register(self, namespace: str, slug: str, numeric_id: int) -> None:
        """Register a slug → id mapping in the given namespace."""
        ns = self._maps.setdefault(namespace, {})
        if slug in ns and ns[slug] != numeric_id:
            logger.warning(
                "Slug '%s' re-registered in namespace '%s': %d → %d",
                slug,
                namespace,
                ns[slug],
                numeric_id,
            )
        ns[slug] = numeric_id

    def resolve(self, namespace: str, slug: str | None) -> int | None:
        """Resolve a slug to its numeric ID. Returns None if slug is None."""
        if slug is None:
            return None
        ns = self._maps.get(namespace, {})
        if slug not in ns:
            raise KeyError(
                f"Unknown slug '{slug}' in namespace '{namespace}'. "
                f"Known: {sorted(ns.keys())}"
            )
        return ns[slug]

    def resolve_required(self, namespace: str, slug: str) -> int:
        """Like resolve(), but raises if slug is None or missing."""
        result = self.resolve(namespace, slug)
        if result is None:
            raise KeyError(f"Required slug is None in namespace '{namespace}'")
        return result

    def has(self, namespace: str, slug: str) -> bool:
        """Check if a slug is registered."""
        return slug in self._maps.get(namespace, {})

    def all_slugs(self, namespace: str) -> set[str]:
        """Return all registered slugs for a namespace."""
        return set(self._maps.get(namespace, {}).keys())


# ── Data models ──────────────────────────────────────────────


@dataclass
class ItemStatModifier:
    stat_name: str
    modifier_value: int


@dataclass
class ItemDef:
    id: int
    slug: str
    name: str
    item_type_id: int
    category_id: int | None = None
    weight_kg: float = 0.001
    volume_liters: float = 0.001
    base_price: int = 0
    is_perishable: bool = False
    base_decay_rate_per_day: float = 0.0
    # How it wears out, and what decides how fast. None: it does not wear out.
    wear_class: str | None = None
    wear_material: str | None = None
    # The group that some places keep better. None: like most goods.
    keeps_as: str | None = None
    is_equipable: bool = False
    equipment_slot_id: int | None = None
    is_craftable: bool = False
    description: str = ""
    stat_modifiers: list[ItemStatModifier] = field(default_factory=list)


@dataclass
class RecipeIngredient:
    item_id: int
    quantity: int


@dataclass
class RecipeDef:
    id: int
    slug: str
    name: str
    description: str = ""
    result_item_id: int = 0
    result_quantity: int = 1
    required_skill_id: int | None = None
    required_skill_level: int = 1
    craft_duration_seconds: int = 10
    required_building_type_id: int | None = None
    ingredients: list[RecipeIngredient] = field(default_factory=list)


@dataclass
class ConstructionCost:
    item_id: int
    quantity: int


@dataclass
class BuildingTypeDef:
    id: int
    slug: str
    name: str
    category_id: int
    specific_type_id: int
    description: str = ""
    construction_duration_seconds: int = 15
    construction_costs: list[ConstructionCost] = field(default_factory=list)


@dataclass
class HarvestYieldDef:
    id: int
    resource_specific_type_id: int
    result_item_id: int
    base_quantity: int = 1
    # From 0 to 100.
    quality_min: float = 50.0
    quality_max: float = 100.0
    required_profession_id: int | None = None
    skill_id: int | None = None
    required_tool_item_id: int | None = None
    tool_bonus_quantity: int = 0
    duration_seconds: int = 30


@dataclass
class LookupEntry:
    id: int
    slug: str
    name: str
    extra: dict[str, Any] = field(default_factory=dict)


@dataclass
class SkillDef:
    """A skill, or a basic gesture when it has no family."""

    id: int
    slug: str
    name: str
    stats: list[str]
    family_id: int | None = None
    base_skill_id: int | None = None


@dataclass
class SkillLink:
    skill_a: int
    skill_b: int
    strength: str


@dataclass
class ProfessionSkills:
    profession_id: int
    main_skill_id: int | None
    second_skill_id: int | None


@dataclass
class NeedDef:
    """A need of the people; expected_from is a rank, 0 for a hamlet."""

    id: int
    slug: str
    name: str
    weight: int
    expected_from: int


@dataclass
class ItemNeed:
    """What an item brings to a need."""

    item_id: int
    need_id: int
    amount: float
    food_group: str


@dataclass
class TraitDef:
    """A trait of birth, an affliction with the need that cures it, or a virtue."""

    id: int
    slug: str
    kind: str
    name: str
    cure_need_id: int | None


@dataclass
class TreeTypeDef:
    id: int
    slug: str
    name: str
    height_m: float
    evergreen: bool
    wild: bool
    orchard: bool
    temp_min_c: int
    temp_max_c: int
    water: str


@dataclass
class BiomeTreeWeight:
    biome_id: int
    tree_type_id: int
    weight: float


@dataclass
class CropDef:
    """A crop, or an orchard. The code reads its settings when the server starts."""

    id: int
    slug: str
    kind: str
    item_id: int
    params: dict[str, Any]


@dataclass
class SpeciesDef:
    """A wild animal. The code reads its settings when the server starts."""

    id: int
    slug: str
    params: dict[str, Any]


@dataclass
class TranslationEntry:
    entity_type: str
    entity_id: int
    language_id: int
    field: str
    value: str


@dataclass
class SeedData:
    resource_categories: list[LookupEntry] = field(default_factory=list)
    resource_specific_types: list[LookupEntry] = field(default_factory=list)
    building_categories: list[LookupEntry] = field(default_factory=list)
    building_specific_types: list[LookupEntry] = field(default_factory=list)
    item_types: list[LookupEntry] = field(default_factory=list)
    equipment_slots: list[LookupEntry] = field(default_factory=list)
    professions: list[LookupEntry] = field(default_factory=list)
    skill_families: list[LookupEntry] = field(default_factory=list)
    skills: list[SkillDef] = field(default_factory=list)
    skill_links: list[SkillLink] = field(default_factory=list)
    profession_skills: list[ProfessionSkills] = field(default_factory=list)
    needs: list[NeedDef] = field(default_factory=list)
    item_needs: list[ItemNeed] = field(default_factory=list)
    traits: list[TraitDef] = field(default_factory=list)

    # Enum-mirror reference tables (no slug column in DB; mirror Rust enums)
    languages: list[LookupEntry] = field(default_factory=list)
    biome_types: list[LookupEntry] = field(default_factory=list)
    action_specific_types: list[LookupEntry] = field(default_factory=list)
    action_types: list[LookupEntry] = field(default_factory=list)
    action_statuses: list[LookupEntry] = field(default_factory=list)
    road_categories: list[LookupEntry] = field(default_factory=list)
    road_types: list[LookupEntry] = field(default_factory=list)
    organization_types: list[LookupEntry] = field(default_factory=list)
    role_types: list[LookupEntry] = field(default_factory=list)
    manufacturing_workshop_types: list[LookupEntry] = field(default_factory=list)
    agriculture_types: list[LookupEntry] = field(default_factory=list)
    animal_breeding_types: list[LookupEntry] = field(default_factory=list)
    entertainment_types: list[LookupEntry] = field(default_factory=list)
    cult_types: list[LookupEntry] = field(default_factory=list)
    commerce_types: list[LookupEntry] = field(default_factory=list)

    items: list[ItemDef] = field(default_factory=list)
    recipes: list[RecipeDef] = field(default_factory=list)
    building_types: list[BuildingTypeDef] = field(default_factory=list)
    harvest_yields: list[HarvestYieldDef] = field(default_factory=list)
    tree_types: list[TreeTypeDef] = field(default_factory=list)
    biome_tree_weights: list[BiomeTreeWeight] = field(default_factory=list)
    crops: list[CropDef] = field(default_factory=list)
    species: list[SpeciesDef] = field(default_factory=list)
    species_capacity: dict[str, float] = field(default_factory=dict)

    translations: list[TranslationEntry] = field(default_factory=list)


# ── JSON loading ─────────────────────────────────────────────


def _load_json(path: Path) -> dict[str, Any]:
    if not path.exists():
        logger.debug("Skipping missing file: %s", path.name)
        return {}
    with path.open(encoding="utf-8") as f:
        data = json.load(f)
    logger.info("Loaded %s", path.name)
    return data


# ── Lookup parsing ───────────────────────────────────────────


def _parse_and_register_lookups(
    raw: dict[str, Any],
    key: str,
    namespace: str,
    resolver: SlugResolver,
) -> list[LookupEntry]:
    entries = []
    for item in raw.get(key, []):
        slug = item["slug"]
        entry = LookupEntry(
            id=item["id"],
            slug=slug,
            name=item["name"],
            extra={
                k: v for k, v in item.items() if k not in ("id", "slug", "name")
            },
        )
        resolver.register(namespace, slug, entry.id)
        entries.append(entry)
    return entries


def _parse_enum_lookups(raw: dict[str, Any], key: str) -> list[LookupEntry]:
    """Parse enum-mirror reference tables (id, name, + extra columns).

    Unlike _parse_and_register_lookups, these have no slug column and are
    not registered in the resolver — nothing references them by slug.
    """
    entries = []
    for item in raw.get(key, []):
        entries.append(
            LookupEntry(
                id=item["id"],
                slug=item.get("slug", ""),
                name=item["name"],
                extra={
                    k: v for k, v in item.items() if k not in ("id", "slug", "name")
                },
            )
        )
    return entries


# ── Item parsing ─────────────────────────────────────────────


def _parse_items(
    raw: dict[str, Any], resolver: SlugResolver
) -> list[ItemDef]:
    items = []
    for item in raw.get("items", []):
        slug = item["slug"]
        modifiers = [
            ItemStatModifier(stat_name=k, modifier_value=v)
            for k, v in item.get("stat_modifiers", {}).items()
        ]

        # Resolve slug references
        item_type_id = resolver.resolve_required("item_type", item["item_type"])
        category_id = resolver.resolve("resource_category", item.get("category"))
        equipment_slot_id = resolver.resolve(
            "equipment_slot", item.get("equipment_slot")
        )

        parsed = ItemDef(
            id=item["id"],
            slug=slug,
            name=item["name"],
            item_type_id=item_type_id,
            category_id=category_id,
            weight_kg=item.get("weight_kg", 0.001),
            volume_liters=item.get("volume_liters", 0.001),
            base_price=item.get("base_price", 0),
            is_perishable=item.get("is_perishable", False),
            base_decay_rate_per_day=item.get("base_decay_rate_per_day", 0.0),
            wear_class=item.get("wear_class"),
            wear_material=item.get("wear_material"),
            keeps_as=item.get("keeps_as"),
            is_equipable=item.get("is_equipable", False),
            equipment_slot_id=equipment_slot_id,
            is_craftable=item.get("is_craftable", False),
            description=item.get("description", ""),
            stat_modifiers=modifiers,
        )
        resolver.register("item", slug, parsed.id)
        items.append(parsed)
    return items


# ── Recipe parsing ───────────────────────────────────────────


def _parse_recipes(
    raw: dict[str, Any], resolver: SlugResolver
) -> list[RecipeDef]:
    recipes = []
    for recipe in raw.get("recipes", []):
        slug = recipe["slug"]
        ingredients = [
            RecipeIngredient(
                item_id=resolver.resolve_required("item", ing["item"]),
                quantity=ing["quantity"],
            )
            for ing in recipe.get("ingredients", [])
        ]

        parsed = RecipeDef(
            id=recipe["id"],
            slug=slug,
            name=recipe["name"],
            description=recipe.get("description", ""),
            result_item_id=resolver.resolve_required(
                "item", recipe["result_item"]
            ),
            result_quantity=recipe.get("result_quantity", 1),
            required_skill_id=resolver.resolve(
                "skill", recipe.get("required_skill")
            ),
            required_skill_level=recipe.get("required_skill_level", 1),
            craft_duration_seconds=recipe.get("craft_duration_seconds", 10),
            required_building_type_id=resolver.resolve(
                "building_type", recipe.get("required_building")
            ),
            ingredients=ingredients,
        )
        resolver.register("recipe", slug, parsed.id)
        recipes.append(parsed)
    return recipes


# ── Building parsing ─────────────────────────────────────────


def _parse_buildings(
    raw: dict[str, Any], resolver: SlugResolver
) -> list[BuildingTypeDef]:
    buildings = []
    for bt in raw.get("building_types", []):
        slug = bt["slug"]
        costs = [
            ConstructionCost(
                item_id=resolver.resolve_required("item", c["item"]),
                quantity=c["quantity"],
            )
            for c in bt.get("construction_costs", [])
        ]

        parsed = BuildingTypeDef(
            id=bt["id"],
            slug=slug,
            name=bt["name"],
            category_id=resolver.resolve_required(
                "building_category", bt["category"]
            ),
            specific_type_id=resolver.resolve_required(
                "building_specific_type", bt["specific_type"]
            ),
            description=bt.get("description", ""),
            construction_duration_seconds=bt.get("construction_duration_seconds", 15),
            construction_costs=costs,
        )
        resolver.register("building_type", slug, parsed.id)
        buildings.append(parsed)
    return buildings


# ── Harvest parsing ──────────────────────────────────────────


def _parse_harvest(
    raw: dict[str, Any], resolver: SlugResolver
) -> list[HarvestYieldDef]:
    yields = []
    for hy in raw.get("harvest_yields", []):
        yields.append(
            HarvestYieldDef(
                id=hy["id"],
                resource_specific_type_id=resolver.resolve_required(
                    "resource_specific_type", hy["resource_type"]
                ),
                result_item_id=resolver.resolve_required(
                    "item", hy["result_item"]
                ),
                base_quantity=hy.get("base_quantity", 1),
                quality_min=hy.get("quality_min", 50.0),
                quality_max=hy.get("quality_max", 100.0),
                required_profession_id=resolver.resolve(
                    "profession", hy.get("required_profession")
                ),
                skill_id=resolver.resolve("skill", hy.get("skill")),
                required_tool_item_id=resolver.resolve(
                    "item", hy.get("required_tool")
                ),
                tool_bonus_quantity=hy.get("tool_bonus_quantity", 0),
                duration_seconds=hy.get("duration_seconds", 30),
            )
        )
    return yields


# ── People parsing ───────────────────────────────────────────


def _parse_people(
    raw: dict[str, Any], resolver: SlugResolver
) -> tuple[
    list[LookupEntry],
    list[SkillDef],
    list[SkillLink],
    list[ProfessionSkills],
    list[TranslationEntry],
]:
    """Parse people.json, the only source of the skills, names included."""
    families = _parse_and_register_lookups(
        raw, "skill_families", "skill_family", resolver
    )
    # The basic gestures first: the skills start from them.
    raw_skills = raw.get("basic_skills", []) + raw.get("skills", [])
    skills = []
    for skill in raw_skills:
        parsed = SkillDef(
            id=skill["id"],
            slug=skill["slug"],
            name=skill["name"],
            stats=skill["stats"],
            family_id=resolver.resolve("skill_family", skill.get("family")),
            base_skill_id=resolver.resolve("skill", skill.get("base")),
        )
        resolver.register("skill", parsed.slug, parsed.id)
        skills.append(parsed)
    links = []
    for link in raw.get("skill_links", []):
        a, b = sorted(resolver.resolve_required("skill", link[k]) for k in "ab")
        links.append(SkillLink(a, b, link["strength"]))
    trades = [
        ProfessionSkills(
            profession_id=resolver.resolve_required("profession", p["profession"]),
            main_skill_id=resolver.resolve("skill", p["main"]),
            second_skill_id=resolver.resolve("skill", p["second"]),
        )
        for p in raw.get("profession_skills", [])
    ]
    translations = [
        TranslationEntry(kind, row["id"], LANG_CODES[lang], "name", row[key])
        for kind, rows in (
            ("skill_family", raw.get("skill_families", [])),
            ("skill", raw_skills),
            ("need", raw.get("needs", [])),
            ("trait", raw.get("traits", [])),
        )
        for row in rows
        for lang, key in (("fr", "name_fr"), ("en", "name"))
    ]
    return families, skills, links, trades, translations


def _parse_needs(
    raw: dict[str, Any], resolver: SlugResolver
) -> tuple[list[NeedDef], list[ItemNeed], list[TraitDef]]:
    """Parse the needs and the traits of people.json. The items must be known."""
    columns = NeedDef.__dataclass_fields__
    needs = []
    for need in raw.get("needs", []):
        needs.append(NeedDef(**{key: need[key] for key in columns}))
        resolver.register("need", need["slug"], need["id"])
    item_needs = [
        ItemNeed(
            item_id=resolver.resolve_required("item", row["item"]),
            need_id=resolver.resolve_required("need", row["need"]),
            amount=row["amount"],
            food_group=row.get("food_group", ""),
        )
        for row in raw.get("item_needs", [])
    ]
    traits = [
        TraitDef(
            id=row["id"],
            slug=row["slug"],
            kind=row["kind"],
            name=row["name"],
            cure_need_id=resolver.resolve("need", row.get("cure")),
        )
        for row in raw.get("traits", [])
    ]
    return needs, item_needs, traits


# ── Tree parsing ─────────────────────────────────────────────


def _parse_trees(
    raw: dict[str, Any], resolver: SlugResolver
) -> tuple[list[TreeTypeDef], list[BiomeTreeWeight], list[TranslationEntry]]:
    """Parse trees.json, the only source of the species, names included.

    ``uses`` and ``drawing`` have no column yet and are left out.
    """
    columns = TreeTypeDef.__dataclass_fields__
    tree_types = []
    translations = []
    for tree in raw.get("tree_types", []):
        parsed = TreeTypeDef(**{k: v for k, v in tree.items() if k in columns})
        resolver.register("tree_type", parsed.slug, parsed.id)
        tree_types.append(parsed)
        for lang_code, name in (("fr", tree["name_fr"]), ("en", tree["name"])):
            translations.append(
                TranslationEntry(
                    "tree_type", parsed.id, LANG_CODES[lang_code], "name", name
                )
            )

    weights = [
        BiomeTreeWeight(
            biome_id=resolver.resolve_required("biome_type", w["biome"]),
            tree_type_id=resolver.resolve_required("tree_type", w["tree"]),
            weight=w["weight"],
        )
        for w in raw.get("biome_tree_weights", [])
    ]
    return tree_types, weights, translations


# ── Crop parsing ─────────────────────────────────────────────


def _parse_crops(
    raw: dict[str, Any], resolver: SlugResolver
) -> tuple[list[CropDef], list[TranslationEntry]]:
    """Parse cultures.json. An orchard has the name of its species."""
    columns = ("id", "slug", "kind", "item", "name", "name_fr")
    rows = raw.get("crops", []) + [
        {"kind": "orchard"} | row for row in raw.get("orchards", [])
    ]
    crops = [
        CropDef(
            id=row["id"],
            slug=row["slug"],
            kind=row["kind"],
            item_id=resolver.resolve_required("item", row["item"]),
            params={k: v for k, v in row.items() if k not in columns},
        )
        for row in rows
    ]
    translations = [
        TranslationEntry("crop", row["id"], LANG_CODES[lang], "name", row[key])
        for row in raw.get("crops", [])
        for lang, key in (("fr", "name_fr"), ("en", "name"))
    ]
    return crops, translations


# ── Wild animals parsing ─────────────────────────────────────


def _parse_species(
    raw: dict[str, Any],
) -> tuple[list[SpeciesDef], list[TranslationEntry]]:
    """Parse betes.json. The animals of the farms are only there to be drawn."""
    columns = ("id", "slug", "name", "name_fr")
    species = [
        SpeciesDef(
            id=row["id"],
            slug=row["slug"],
            params={k: v for k, v in row.items() if k not in columns},
        )
        for row in raw["wild"]
    ]
    translations = [
        TranslationEntry("species", row["id"], LANG_CODES[lang], "name", row[key])
        for row in raw["wild"]
        for lang, key in (("fr", "name_fr"), ("en", "name"))
    ]
    return species, translations


# ── Translation parsing ──────────────────────────────────────


def _parse_translations(
    raw: dict[str, Any], resolver: SlugResolver
) -> list[TranslationEntry]:
    """Parse translations, resolving slug keys to numeric entity IDs.

    Expected format::

        {
            "item": {
                "ironSword": {"name": {"fr": "Épée en fer", "en": "Iron Sword"}}
            }
        }
    """
    # Map translation entity_type → resolver namespace
    namespace_map = {
        "item": "item",
        "recipe": "recipe",
        "building_type": "building_type",
        "profession": "profession",
        "skill": "skill",
        "resource_category": "resource_category",
    }

    entries = []
    for entity_type, entities in raw.items():
        namespace = namespace_map.get(entity_type)
        if namespace is None:
            logger.warning("Unknown translation entity_type '%s'", entity_type)
            continue

        for slug, fields in entities.items():
            entity_id = resolver.resolve(namespace, slug)
            if entity_id is None:
                logger.warning(
                    "Translation references unknown slug '%s' "
                    "in namespace '%s' — skipping",
                    slug,
                    namespace,
                )
                continue

            for field_name, lang_values in fields.items():
                for lang_code, value in lang_values.items():
                    language_id = LANG_CODES.get(lang_code)
                    if language_id is None:
                        logger.warning(
                            "Unknown language code '%s' for %s:%s.%s",
                            lang_code,
                            entity_type,
                            slug,
                            field_name,
                        )
                        continue
                    entries.append(
                        TranslationEntry(
                            entity_type=entity_type,
                            entity_id=entity_id,
                            language_id=language_id,
                            field=field_name,
                            value=value,
                        )
                    )
    return entries


def _parse_encyclopedia(
    data_dir: Path, people: dict[str, Any], resolver: SlugResolver
) -> list[TranslationEntry]:
    """Parse the sentences of the encyclopedia: one file for each language that has one."""
    # What has no table of its own is numbered in people.json.
    for kind, table in (
        ("stat", "stats"),
        ("stress", "stress_levels"),
        ("world", "topics"),
    ):
        for row in people.get(table, []):
            resolver.register(kind, row["slug"], row["id"])
    # The other kinds have the name of what they are about.
    kinds = {"family": "skill_family", "fundamental": "skill"}
    entries = [
        TranslationEntry("world", row["id"], LANG_CODES[lang], "name", row[key])
        for row in people.get("topics", [])
        for lang, key in (("fr", "name_fr"), ("en", "name"))
    ]
    for lang, language_id in LANG_CODES.items():
        path = data_dir / f"encyclopedia.{lang}.json"
        if not path.exists():
            continue
        for kind, sentences in _load_json(path).items():
            entity_type = kinds.get(kind, kind)
            entries += [
                TranslationEntry(
                    entity_type,
                    resolver.resolve_required(entity_type, slug),
                    language_id,
                    "summary",
                    sentence,
                )
                for slug, sentence in sentences.items()
            ]
    return entries


# ── Main loader ──────────────────────────────────────────────


def load_seed_data(data_dir: Path) -> SeedData:
    """Load all seed data, resolving slug references to numeric IDs.

    Loading order:
      1. lookups and people (build slug→id maps)
      2. items (reference lookup slugs, register item slugs)
      3. buildings (reference lookup + item slugs, register building slugs)
      4. recipes (reference item + skill + building slugs)
      5. harvest (reference resource_specific_type + item + profession slugs)
      6. trees (reference biome names)
      7. crops (reference item slugs)
      8. wild animals
      9. translations (resolve all slugs to IDs)
    """
    resolver = SlugResolver()

    # 1. Lookups
    lookups_raw = _load_json(data_dir / "lookups.json")

    resource_categories = _parse_and_register_lookups(
        lookups_raw, "resource_categories", "resource_category", resolver
    )
    resource_specific_types = _parse_and_register_lookups(
        lookups_raw, "resource_specific_types", "resource_specific_type", resolver
    )
    building_categories = _parse_and_register_lookups(
        lookups_raw, "building_categories", "building_category", resolver
    )
    building_specific_types = _parse_and_register_lookups(
        lookups_raw, "building_specific_types", "building_specific_type", resolver
    )
    item_types = _parse_and_register_lookups(
        lookups_raw, "item_types", "item_type", resolver
    )
    equipment_slots = _parse_and_register_lookups(
        lookups_raw, "equipment_slots", "equipment_slot", resolver
    )
    professions = _parse_and_register_lookups(
        lookups_raw, "professions", "profession", resolver
    )
    people_raw = _load_json(data_dir / "people.json")
    skill_families, skills, skill_links, profession_skills, skill_names = (
        _parse_people(people_raw, resolver)
    )

    # Enum-mirror reference tables (no slug; mirror Rust enums)
    languages = _parse_enum_lookups(lookups_raw, "languages")
    biome_types = _parse_enum_lookups(lookups_raw, "biome_types")
    for biome in biome_types:
        resolver.register("biome_type", biome.name, biome.id)
    action_specific_types = _parse_enum_lookups(lookups_raw, "action_specific_types")
    action_types = _parse_enum_lookups(lookups_raw, "action_types")
    action_statuses = _parse_enum_lookups(lookups_raw, "action_statuses")
    road_categories = _parse_enum_lookups(lookups_raw, "road_categories")
    road_types = _parse_enum_lookups(lookups_raw, "road_types")
    organization_types = _parse_enum_lookups(lookups_raw, "organization_types")
    role_types = _parse_enum_lookups(lookups_raw, "role_types")
    manufacturing_workshop_types = _parse_enum_lookups(
        lookups_raw, "manufacturing_workshop_types"
    )
    agriculture_types = _parse_enum_lookups(lookups_raw, "agriculture_types")
    animal_breeding_types = _parse_enum_lookups(lookups_raw, "animal_breeding_types")
    entertainment_types = _parse_enum_lookups(lookups_raw, "entertainment_types")
    cult_types = _parse_enum_lookups(lookups_raw, "cult_types")
    commerce_types = _parse_enum_lookups(lookups_raw, "commerce_types")

    # Resolve category slug in resource_specific_types
    for entry in resource_specific_types:
        cat_slug = entry.extra.pop("category", None)
        if cat_slug is not None:
            entry.extra["category_id"] = resolver.resolve_required(
                "resource_category", cat_slug
            )

    # 2. Items
    items_raw = _load_json(data_dir / "items.json")
    items = _parse_items(items_raw, resolver)
    needs, item_needs, traits = _parse_needs(people_raw, resolver)

    # 3. Buildings (need item slugs for construction costs)
    buildings_raw = _load_json(data_dir / "buildings.json")
    building_types = _parse_buildings(buildings_raw, resolver)

    # 4. Recipes (need item + skill + building slugs)
    recipes_raw = _load_json(data_dir / "recipes.json")
    recipes = _parse_recipes(recipes_raw, resolver)

    # 5. Harvest (need resource_specific_type + item + profession slugs)
    harvest_raw = _load_json(data_dir / "harvest.json")
    harvest_yields = _parse_harvest(harvest_raw, resolver)

    # 6. Trees (need biome names)
    trees_raw = _load_json(data_dir / "trees.json")
    tree_types, biome_tree_weights, tree_names = _parse_trees(trees_raw, resolver)

    # 7. Crops and orchards (need item slugs)
    crops_raw = _load_json(data_dir / "cultures.json")
    crops, crop_names = _parse_crops(crops_raw, resolver)

    # 8. Wild animals
    beasts_raw = _load_json(data_dir / "betes.json")
    species, species_names = _parse_species(beasts_raw)

    # 9. Translations (need all slugs)
    translations_raw = _load_json(data_dir / "translations.json")
    translations = (
        _parse_translations(translations_raw, resolver)
        + tree_names
        + crop_names
        + species_names
        + skill_names
        + _parse_encyclopedia(data_dir, people_raw, resolver)
    )

    return SeedData(
        resource_categories=resource_categories,
        resource_specific_types=resource_specific_types,
        building_categories=building_categories,
        building_specific_types=building_specific_types,
        item_types=item_types,
        equipment_slots=equipment_slots,
        professions=professions,
        skill_families=skill_families,
        skills=skills,
        skill_links=skill_links,
        profession_skills=profession_skills,
        needs=needs,
        item_needs=item_needs,
        traits=traits,
        languages=languages,
        biome_types=biome_types,
        action_specific_types=action_specific_types,
        action_types=action_types,
        action_statuses=action_statuses,
        road_categories=road_categories,
        road_types=road_types,
        organization_types=organization_types,
        role_types=role_types,
        manufacturing_workshop_types=manufacturing_workshop_types,
        agriculture_types=agriculture_types,
        animal_breeding_types=animal_breeding_types,
        entertainment_types=entertainment_types,
        cult_types=cult_types,
        commerce_types=commerce_types,
        items=items,
        recipes=recipes,
        building_types=building_types,
        harvest_yields=harvest_yields,
        tree_types=tree_types,
        biome_tree_weights=biome_tree_weights,
        crops=crops,
        species=species,
        species_capacity=beasts_raw["settings"]["capacity"],
        translations=translations,
    )
