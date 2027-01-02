-- Territory, lot 4: the guard of the parcels, and the ranks that come and go.
-- It adds three columns and three names to lists: no domain, no cell, no building and no rank
-- changes. The parcels start from the state they have, 100 for all, on the day it is run.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20270107_surveys.sql, then start the
-- new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regclass('organizations.surveys') IS NULL THEN
        RAISE EXCEPTION '20270107_surveys.sql has to be run first';
    END IF;
    IF EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'organizations'
               AND table_name = 'parcels' AND column_name = 'seen_at') THEN
        RAISE EXCEPTION '20270108_ranks.sql was already run: nothing to do';
    END IF;
END $$;

-- The largest rank. The others are already there: Hamlet, Village, Town and City.
INSERT INTO organizations.organization_types (id, name, category) VALUES (10, 'Metropolis', 'Territorial')
ON CONFLICT DO NOTHING;
INSERT INTO actions.action_types (id, name) VALUES (11, 'Guard') ON CONFLICT DO NOTHING;
INSERT INTO actions.action_specific_types (id, name) VALUES (10, 'Guard') ON CONFLICT DO NOTHING;

-- When `condition` was so: what came since is counted from there.
ALTER TABLE organizations.parcels ADD COLUMN seen_at timestamptz NOT NULL DEFAULT now();

ALTER TABLE organizations.organizations
    ADD COLUMN rank_ready_since timestamptz,    -- since when it has all that the next rank asks for
    ADD COLUMN rank_short_since timestamptz;    -- since when it has too few people for its own

COMMIT;
