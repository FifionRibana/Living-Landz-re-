-- The people, lot 2: needs, happiness, tiredness and stress.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_people.sql, then start
-- the new server: its game-seed fills the needs. If it was already run, it changes nothing.
BEGIN;

DO $$ BEGIN
    IF to_regclass('units.needs') IS NOT NULL THEN
        RAISE EXCEPTION '20261231_people_needs.sql was already run: nothing to do';
    END IF;
    IF to_regclass('units.skill_families') IS NULL THEN
        RAISE EXCEPTION 'Run 20261231_people.sql first';
    END IF;
END $$;

-- A harvest names a precise resource: with the wrong table behind it, game, stone, clay and wild
-- fruit could not be harvested on a fresh database.
ALTER TABLE actions.harvest_resource_actions
    DROP CONSTRAINT IF EXISTS harvest_resource_actions_resource_type_id_fkey,
    ADD CONSTRAINT harvest_resource_actions_resource_type_id_fkey
        FOREIGN KEY (resource_type_id) REFERENCES resources.resource_specific_types(id) NOT VALID;

-- ---------- Needs ----------
CREATE TABLE units.needs (
    id            smallint PRIMARY KEY,
    slug          varchar(64) NOT NULL UNIQUE,
    name          varchar NOT NULL,
    weight        smallint NOT NULL CHECK (weight > 0),
    expected_from smallint NOT NULL     -- rank of the domain: 0 hamlet, 1 village, 2 town...
);

CREATE TABLE resources.item_needs (     -- what an item brings
    item_id    integer  NOT NULL REFERENCES resources.items(id),
    need_id    smallint NOT NULL REFERENCES units.needs(id),
    amount     double precision NOT NULL CHECK (amount > 0),
    food_group varchar(16) NOT NULL DEFAULT '',
    PRIMARY KEY (item_id, need_id)
);

COMMIT;
