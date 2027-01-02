-- Territory, lot 3: the teams that mark out a new parcel.
-- It only adds two empty tables: nothing that exists changes.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20270106_parcels.sql, then start the
-- new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regclass('organizations.parcels') IS NULL THEN
        RAISE EXCEPTION '20270106_parcels.sql has to be run first';
    END IF;
    IF to_regclass('organizations.surveys') IS NOT NULL THEN
        RAISE EXCEPTION '20270107_surveys.sql was already run: nothing to do';
    END IF;
END $$;

CREATE TABLE organizations.surveys (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    organization_id bigint NOT NULL REFERENCES organizations.organizations (id) ON DELETE CASCADE,
    seed_q          integer NOT NULL,                       -- never told to a client before the end
    seed_r          integer NOT NULL,
    surveyor_id     bigint REFERENCES units.units (id) ON DELETE SET NULL,
    packed          double precision NOT NULL,              -- rations taken along
    food            double precision NOT NULL CHECK (food >= 0),  -- those left
    posts           smallint NOT NULL DEFAULT 0,            -- already set: all the rest is computed again
    next_at         timestamptz NOT NULL,                   -- when the next one will be
    outcome         varchar(8) CHECK (outcome IN ('done', 'taken', 'recalled', 'lost')),
    started_at      timestamptz NOT NULL DEFAULT now(),
    ended_at        timestamptz,
    report          jsonb,                                  -- what the player has not read yet
    CHECK ((outcome IS NULL) = (ended_at IS NULL))
);
CREATE UNIQUE INDEX surveys_one_at_a_time ON organizations.surveys (organization_id) WHERE outcome IS NULL;
CREATE INDEX surveys_due ON organizations.surveys (next_at) WHERE outcome IS NULL;

-- Who is away, and where each comes back to. Nobody is in two teams.
CREATE TABLE organizations.survey_members (
    unit_id    bigint PRIMARY KEY REFERENCES units.units (id) ON DELETE CASCADE,
    survey_id  bigint NOT NULL REFERENCES organizations.surveys (id) ON DELETE CASCADE,
    from_q     integer NOT NULL,
    from_r     integer NOT NULL,
    from_x     integer NOT NULL,                            -- its chunk
    from_y     integer NOT NULL,
    slot_type  varchar(20),
    slot_index integer
);
CREATE INDEX survey_members_by_survey ON organizations.survey_members (survey_id);

COMMIT;
