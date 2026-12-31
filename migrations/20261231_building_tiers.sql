-- The buildings, lot 4: the sizes of each one, and what they are made with.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_building_cells.sql,
-- then start the new server: it gives their first size to the buildings that are already there.
-- It changes no other table. If it was already run, it changes nothing.
BEGIN;

DO $$ BEGIN
    IF to_regclass('buildings.building_tiers') IS NOT NULL THEN
        RAISE EXCEPTION '20261231_building_tiers.sql was already run: nothing to do';
    END IF;
END $$;

-- One line per size, built or under way. Dwellings have none.
CREATE TABLE buildings.building_tiers (
    building_id bigint   NOT NULL REFERENCES buildings.buildings_base(id) ON DELETE CASCADE,
    tier        smallint NOT NULL CHECK (tier BETWEEN 1 AND 3),
    wall        text     NOT NULL,      -- colombage, gres... as in batiments.json
    roof        text     NOT NULL,      -- tuile, ardoise...
    action_id   bigint   UNIQUE,        -- the site under way; empty once it is finished
    started_at  bigint   NOT NULL,      -- in seconds, as in scheduled_actions
    ends_at     bigint   NOT NULL CHECK (ends_at >= started_at),
    PRIMARY KEY (building_id, tier)
);

COMMIT;
