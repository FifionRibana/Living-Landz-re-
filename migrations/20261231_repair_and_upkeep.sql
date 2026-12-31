-- Quality and wear, lot 3: objects are repaired, buildings wear out, are maintained, or fall to
-- ruin. Nothing is lost: every object and every building starts in the best condition.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_objects_at_work.sql,
-- then start the new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'resources'
               AND table_name = 'item_instances' AND column_name = 'condition_max') THEN
        RAISE EXCEPTION '20261231_repair_and_upkeep.sql was already run: nothing to do';
    END IF;
END $$;

-- ---------- Objects ----------
ALTER TABLE resources.item_instances
    ADD COLUMN condition_max real NOT NULL DEFAULT 100 CHECK (condition_max BETWEEN 0 AND 100);
COMMENT ON COLUMN resources.item_instances.condition_max IS 'Each repair lowers it a little';

-- ---------- Buildings ----------
-- durability and damage were always 1 and 0: the condition takes their place.
ALTER TABLE buildings.buildings_base
    ADD COLUMN condition   real        NOT NULL DEFAULT 100 CHECK (condition BETWEEN 0 AND 100),
    ADD COLUMN computed_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN closed_at   timestamptz;
UPDATE buildings.buildings_base SET condition = greatest(0, least(100, 100 * (durability - damage)));
ALTER TABLE buildings.buildings_base DROP COLUMN durability, DROP COLUMN damage;
COMMENT ON COLUMN buildings.buildings_base.computed_at IS 'When the condition was right';
COMMENT ON COLUMN buildings.buildings_base.closed_at IS 'Since when it is closed: it then loses its pieces';

-- ---------- What the player decides ----------
ALTER TABLE organizations.organizations
    ADD COLUMN repair_below real NOT NULL DEFAULT 50 CHECK (repair_below BETWEEN 0 AND 100),
    ADD COLUMN upkeep_below real NOT NULL DEFAULT 70 CHECK (upkeep_below BETWEEN 0 AND 100);
COMMENT ON COLUMN organizations.organizations.repair_below IS 'Objects under this condition are repaired; 0 for never';
COMMENT ON COLUMN organizations.organizations.upkeep_below IS 'The same for the buildings';

-- A repair takes a part of an ingot: what is left of it waits for the next one.
CREATE TABLE organizations.started_materials (
    organization_id bigint  NOT NULL REFERENCES organizations.organizations (id) ON DELETE CASCADE,
    item_id         integer NOT NULL REFERENCES resources.items (id) ON DELETE CASCADE,
    parts           float8  NOT NULL CHECK (parts BETWEEN 0 AND 1),
    PRIMARY KEY (organization_id, item_id)
);

-- ---------- The work ----------
INSERT INTO actions.action_types (id, name) VALUES (9, 'Repair') ON CONFLICT DO NOTHING;
INSERT INTO actions.action_specific_types (id, name) VALUES (8, 'Repair') ON CONFLICT DO NOTHING;
-- Only one of the two; none once it is gone.
CREATE TABLE actions.repair_actions (
    action_id        bigint PRIMARY KEY REFERENCES actions.scheduled_actions (id) ON DELETE CASCADE,
    item_instance_id bigint REFERENCES resources.item_instances (id) ON DELETE SET NULL,
    building_id      bigint REFERENCES buildings.buildings_base (id) ON DELETE SET NULL,
    then_action_id   bigint REFERENCES actions.scheduled_actions (id) ON DELETE SET NULL,
    CHECK (num_nonnulls(item_instance_id, building_id) <= 1)
);
COMMENT ON COLUMN actions.repair_actions.then_action_id IS 'The work whose next round comes after';
CREATE INDEX idx_repair_actions_item ON actions.repair_actions (item_instance_id) WHERE item_instance_id IS NOT NULL;
CREATE INDEX idx_repair_actions_building ON actions.repair_actions (building_id) WHERE building_id IS NOT NULL;

COMMIT;
