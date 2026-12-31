-- Quality and wear, lot 2: each object has a condition, an author and its materials; people wear
-- one object, not one of its kind; a craft has a pace and may ask for good materials.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_goods_piles.sql, then
-- start the new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'resources'
               AND table_name = 'item_instances' AND column_name = 'condition') THEN
        RAISE EXCEPTION '20261231_objects_at_work.sql was already run: nothing to do';
    END IF;
END $$;

-- ---------- The history of an object ----------
ALTER TABLE resources.item_instances
    ADD COLUMN condition  real NOT NULL DEFAULT 100 CHECK (condition BETWEEN 0 AND 100),
    ADD COLUMN maker_id   bigint REFERENCES units.units (id) ON DELETE SET NULL,
    ADD COLUMN maker_name varchar(200),
    ADD COLUMN made_of    jsonb NOT NULL DEFAULT '[]',
    ADD COLUMN masterwork boolean NOT NULL DEFAULT false;
COMMENT ON COLUMN resources.item_instances.condition IS 'Goes down when it is used, never by itself';
COMMENT ON COLUMN resources.item_instances.maker_name IS 'Outlives the one who made it';
COMMENT ON COLUMN resources.item_instances.made_of IS '[{"item": id, "quality": q}]';
CREATE INDEX idx_item_instances_maker ON resources.item_instances (maker_id) WHERE maker_id IS NOT NULL;

-- ---------- What people have on them ----------
-- Nothing ever wrote this table: whatever it holds names no object, and goes.
DELETE FROM units.unit_equipment;
ALTER TABLE units.unit_equipment
    DROP COLUMN item_id,
    ADD COLUMN item_instance_id bigint NOT NULL UNIQUE
        REFERENCES resources.item_instances (id) ON DELETE CASCADE,
    ADD COLUMN chosen boolean NOT NULL DEFAULT false;
COMMENT ON COLUMN units.unit_equipment.chosen IS 'Given by the player: nobody else takes it for a work';

-- ---------- The orders ----------
ALTER TABLE actions.craft_resource_actions
    ADD COLUMN pace varchar(16) NOT NULL DEFAULT 'normal' CHECK (pace IN ('rushed', 'normal', 'careful')),
    ADD COLUMN least_quality real NOT NULL DEFAULT 0 CHECK (least_quality BETWEEN 0 AND 100);
COMMENT ON COLUMN actions.craft_resource_actions.least_quality IS 'Asked of the materials, from 0 to 100';

COMMIT;
