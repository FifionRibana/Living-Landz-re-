-- Quality and wear, lot 1: one row per pile of goods, and no longer one per unit.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after the scripts of the buildings
-- (20261231_building_cells.sql, 20261231_building_tiers.sql), then start the new server.
-- Quality goes from 0..1 to 0..100. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'resources'
               AND table_name = 'item_instances' AND column_name = 'quantity') THEN
        RAISE EXCEPTION '20261231_goods_piles.sql was already run: nothing to do';
    END IF;
END $$;

-- It wrote the decay at each change of a row, in columns that go away.
DROP TRIGGER trigger_update_item_decay ON resources.item_instances;
DROP FUNCTION resources.update_item_decay();

-- ---------- What an item is ----------
ALTER TABLE resources.items
    ALTER COLUMN base_decay_rate_per_day TYPE real,
    ADD COLUMN wear_class    varchar(16) CHECK (wear_class IN
        ('tool', 'clothing', 'weapon', 'shield', 'armor', 'furniture', 'saddlery')),
    ADD COLUMN wear_material varchar(16) CHECK (wear_material IN
        ('wood', 'copper', 'bronze', 'iron', 'steel', 'leather', 'linen', 'wool')),
    ADD CONSTRAINT chk_wear CHECK ((wear_class IS NULL) = (wear_material IS NULL));
COMMENT ON COLUMN resources.items.wear_class IS 'How it wears out; empty: it does not, and piles up';
-- As in tools/game_seed/data/items.json, for the piles below.
UPDATE resources.items i SET wear_class = w.class, wear_material = w.material
FROM (VALUES
    ('ironPickaxe', 'tool', 'iron'), ('ironAxe', 'tool', 'iron'), ('hammer', 'tool', 'iron'),
    ('tools', 'tool', 'iron'), ('fishingRod', 'tool', 'wood'),
    ('ironSword', 'weapon', 'iron'), ('woodenBow', 'weapon', 'wood'), ('ironShield', 'shield', 'iron'),
    ('leatherHelmet', 'armor', 'leather'), ('leatherChest', 'armor', 'leather'),
    ('leatherPants', 'armor', 'leather'), ('leatherBoots', 'armor', 'leather'),
    ('smallBackpack', 'saddlery', 'leather'), ('largeBackpack', 'saddlery', 'leather'),
    ('furniture', 'furniture', 'wood')
) w (slug, class, material) WHERE i.slug = w.slug;

ALTER TABLE resources.harvest_yields
    ALTER COLUMN quality_min DROP DEFAULT,
    ALTER COLUMN quality_max DROP DEFAULT,
    ALTER COLUMN quality_min TYPE real USING (quality_min * 100)::real,
    ALTER COLUMN quality_max TYPE real USING (quality_max * 100)::real,
    ALTER COLUMN quality_min SET DEFAULT 50,
    ALTER COLUMN quality_max SET DEFAULT 100;

-- ---------- The piles ----------
ALTER TABLE resources.item_instances DROP CONSTRAINT chk_quality, DROP CONSTRAINT chk_current_decay;
ALTER TABLE resources.item_instances
    ALTER COLUMN quality DROP DEFAULT,
    ALTER COLUMN quality TYPE real USING (quality * 100)::real,
    ALTER COLUMN quality SET DEFAULT 50,
    ADD COLUMN quantity    integer     NOT NULL DEFAULT 1 CHECK (quantity > 0),
    ADD COLUMN freshness   real        NOT NULL DEFAULT 100 CHECK (freshness BETWEEN 0 AND 100),
    ADD COLUMN computed_at timestamptz NOT NULL DEFAULT now(),      -- when the freshness was right
    ADD COLUMN building_id bigint      REFERENCES buildings.buildings_base(id),
    ADD CONSTRAINT chk_quality CHECK (quality BETWEEN 0 AND 100);
UPDATE resources.item_instances
SET freshness = 100 * (1 - coalesce(current_decay, 0)),
    computed_at = coalesce(last_decay_update, created_at, now());
ALTER TABLE resources.item_instances DROP COLUMN current_decay, DROP COLUMN last_decay_update;
COMMENT ON TABLE  resources.item_instances IS 'Piles of goods. Only goods.rs in the server writes here';
COMMENT ON COLUMN resources.item_instances.quality IS 'From 0 to 100, never changes';
CREATE INDEX idx_item_instances_building ON resources.item_instances (building_id)
    WHERE building_id IS NOT NULL;

-- What belongs to someone is with them, not on a cell too.
UPDATE resources.item_instances SET world_cell_q = NULL, world_cell_r = NULL
WHERE owner_unit_id IS NOT NULL OR world_cell_q IS NULL OR world_cell_r IS NULL;
-- Goods of people who are gone for good, or that are nowhere: nothing could reach them any more.
-- Those of a treasury stay, for it points to them.
UPDATE resources.item_instances x SET owner_unit_id = NULL
WHERE NOT EXISTS (SELECT FROM units.units u WHERE u.id = x.owner_unit_id);
DELETE FROM resources.item_instances x
WHERE owner_unit_id IS NULL AND world_cell_q IS NULL
  AND NOT EXISTS (SELECT FROM organizations.treasury_items t WHERE t.item_instance_id = x.id);
-- One place at most: someone, a building or a cell. None is a treasury. What people own goes with
-- them.
ALTER TABLE resources.item_instances
    ADD CONSTRAINT item_instances_owner_unit_id_fkey FOREIGN KEY (owner_unit_id)
        REFERENCES units.units(id) ON DELETE CASCADE,
    ADD CONSTRAINT chk_place CHECK (num_nonnulls(owner_unit_id, building_id, world_cell_q) <= 1),
    ADD CONSTRAINT chk_cell CHECK ((world_cell_q IS NULL) = (world_cell_r IS NULL));

-- Put together what is alike. An object that wears out stays alone, for it has a history. So do
-- those of a treasury: it points to them, and deleting them would empty it.
WITH piles AS (
    SELECT min(x.id) AS keep, array_agg(x.id) AS ids, count(*) AS quantity, avg(x.quality) AS quality,
           avg(x.freshness) AS freshness,
           to_timestamp(avg(extract(epoch FROM x.computed_at))) AS computed_at
    FROM resources.item_instances x JOIN resources.items i ON i.id = x.item_id
    WHERE i.wear_class IS NULL
      AND NOT EXISTS (SELECT FROM organizations.treasury_items t WHERE t.item_instance_id = x.id)
    GROUP BY x.item_id, x.owner_unit_id, x.world_cell_q, x.world_cell_r,
             round(x.quality / 5), round(x.freshness / 10)
    HAVING count(*) > 1
), others AS (
    DELETE FROM resources.item_instances x USING piles p WHERE x.id = ANY (p.ids) AND x.id <> p.keep
)
UPDATE resources.item_instances x
SET quantity = p.quantity, quality = p.quality, freshness = p.freshness, computed_at = p.computed_at
FROM piles p WHERE x.id = p.keep;

-- ---------- The buildings ----------
-- Nobody chose their quality: it was 1 for all. They are ordinary, as those to come.
UPDATE buildings.buildings_base SET quality = 50;
ALTER TABLE buildings.buildings_base
    ALTER COLUMN quality SET DEFAULT 50,
    ADD CONSTRAINT chk_quality CHECK (quality BETWEEN 0 AND 100);

-- ---------- The other inventory ----------
-- Nothing ever read nor wrote it.
DROP TABLE units.unit_inventory;

COMMIT;
