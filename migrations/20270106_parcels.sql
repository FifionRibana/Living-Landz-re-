-- Territory, lot 2: the parcels that the domains hold, and the secret number their shapes come from.
-- It only adds two tables: no domain, no cell and no building changes. When it starts, the new
-- server writes one line for each domain already founded: the parcel it starts from.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20270105_groups.sql, then start the
-- new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regclass('combat.groups') IS NULL THEN
        RAISE EXCEPTION '20270105_groups.sql has to be run first';
    END IF;
    IF to_regclass('organizations.parcels') IS NOT NULL THEN
        RAISE EXCEPTION '20270106_parcels.sql was already run: nothing to do';
    END IF;
END $$;

-- Drawn here, once, and never shown: with it, anyone could draw the limits of all the parcels.
-- Changing it moves them all, so it has to be kept with the rest of the database.
CREATE TABLE organizations.parcel_secret (
    one   boolean PRIMARY KEY DEFAULT true CHECK (one),
    value bigint NOT NULL
);
INSERT INTO organizations.parcel_secret (value)
VALUES (('x' || left(md5(gen_random_uuid()::text || gen_random_uuid()::text), 16))::bit(64)::bigint);

-- One line for each parcel held. Its cells stay in territory_cells.
CREATE TABLE organizations.parcels (
    organization_id bigint NOT NULL REFERENCES organizations.organizations (id) ON DELETE CASCADE,
    seed_q     integer NOT NULL,
    seed_r     integer NOT NULL,
    home       boolean NOT NULL DEFAULT false,      -- the first one: it costs nothing and is never lost
    steps      smallint NOT NULL DEFAULT 0 CHECK (steps >= 0),  -- parcels to go through from the first one
    condition  real NOT NULL DEFAULT 100 CHECK (condition BETWEEN 0 AND 100),
    kept_until timestamptz NOT NULL DEFAULT now(),  -- its guard is paid until then
    claimed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (seed_q, seed_r)                    -- a parcel has only one master
);
CREATE INDEX parcels_of ON organizations.parcels (organization_id);
CREATE UNIQUE INDEX parcels_one_home ON organizations.parcels (organization_id) WHERE home;

COMMIT;
