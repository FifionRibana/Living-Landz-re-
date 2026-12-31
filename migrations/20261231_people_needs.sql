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

-- ---------- How people are ----------
ALTER TABLE units.unit_derived_stats DROP CONSTRAINT chk_happiness;
ALTER TABLE units.unit_derived_stats
    DROP COLUMN mental_health,          -- stress takes its place
    ALTER COLUMN happiness TYPE double precision,
    ADD COLUMN fatigue double precision NOT NULL DEFAULT 0 CHECK (fatigue BETWEEN 0 AND 100),
    ADD COLUMN stress  double precision NOT NULL DEFAULT 0 CHECK (stress  BETWEEN 0 AND 100),
    ADD COLUMN resting boolean NOT NULL DEFAULT false,
    ADD COLUMN soothed boolean NOT NULL DEFAULT false,      -- a tavern, a temple or baths in the domain
    ADD COLUMN unhappy_days double precision NOT NULL DEFAULT 0,    -- in a row, for leaving
    ADD COLUMN felt_at timestamptz NOT NULL DEFAULT now(),  -- fatigue and stress are counted up to there
    ADD CONSTRAINT chk_happiness CHECK (happiness BETWEEN 0 AND 100);
-- Nobody without a condition.
INSERT INTO units.unit_derived_stats (unit_id) SELECT id FROM units.units ON CONFLICT DO NOTHING;
-- Replaced by the needs; the server never filled it.
DROP TABLE units.unit_consumption_demands;

-- An order given in spite of fatigue goes on without rest, until another one.
ALTER TABLE actions.scheduled_actions ADD COLUMN forced boolean NOT NULL DEFAULT false;

CREATE TABLE units.unit_needs (         -- as of the last hour, from 0 to 1
    unit_id      bigint   NOT NULL REFERENCES units.units(id) ON DELETE CASCADE,
    need_id      smallint NOT NULL REFERENCES units.needs(id),
    satisfaction double precision NOT NULL CHECK (satisfaction BETWEEN 0 AND 1),
    PRIMARY KEY (unit_id, need_id)
);

-- ---------- Domains ----------
ALTER TABLE organizations.organizations
    ADD COLUMN lived_until timestamptz NOT NULL DEFAULT now(),  -- needs are counted up to there
    ADD COLUMN population_happiness double precision NOT NULL DEFAULT 50
        CHECK (population_happiness BETWEEN 0 AND 100),
    ADD COLUMN population_unhappy_days double precision NOT NULL DEFAULT 0;

CREATE TABLE organizations.population_needs (   -- the anonymous inhabitants, as one
    organization_id bigint   NOT NULL REFERENCES organizations.organizations(id) ON DELETE CASCADE,
    need_id         smallint NOT NULL REFERENCES units.needs(id),
    satisfaction    double precision NOT NULL CHECK (satisfaction BETWEEN 0 AND 1),
    PRIMARY KEY (organization_id, need_id)
);

CREATE TABLE organizations.started_goods (      -- what is left of a loaf already cut
    organization_id bigint      NOT NULL REFERENCES organizations.organizations(id) ON DELETE CASCADE,
    need_id         smallint    NOT NULL REFERENCES units.needs(id),
    food_group      varchar(16) NOT NULL DEFAULT '',
    parts           double precision NOT NULL CHECK (parts >= 0),
    PRIMARY KEY (organization_id, need_id, food_group)
);

COMMIT;
