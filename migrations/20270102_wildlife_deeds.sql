-- Wild animals, lot 4: the animals of sheepfolds, hen houses and apiaries, the fences, what the
-- wild ones eat in the fields, and the nights they came.
-- It adds two empty tables and two columns to farming.fields, which change no field.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_wildlife.sql, then
-- start the new server: it gives its animals to each building that stands. It is all done, or
-- nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regclass('wildlife.livestock') IS NOT NULL THEN
        RAISE EXCEPTION '20270102_wildlife_deeds.sql was already run: nothing to do';
    END IF;
END $$;

ALTER TABLE farming.fields
    ADD COLUMN eaten  double precision NOT NULL DEFAULT 0 CHECK (eaten BETWEEN 0 AND 1),
    ADD COLUMN fenced boolean NOT NULL DEFAULT false;
COMMENT ON COLUMN farming.fields.eaten IS 'The part of the next harvest that wild animals ate';

-- Sheep, hens or hives: only how many a building has left.
CREATE TABLE wildlife.livestock (
    building_id bigint   PRIMARY KEY REFERENCES buildings.buildings_base (id) ON DELETE CASCADE,
    count       smallint NOT NULL CHECK (count >= 0),
    fenced      boolean  NOT NULL DEFAULT false,
    indoors     boolean  NOT NULL DEFAULT false   -- at night, as long as someone is there to do it
);

-- One row for each night and place, whatever the number of attacks: one alert each.
CREATE TABLE wildlife.raids (
    building_id bigint      NOT NULL REFERENCES wildlife.livestock (building_id) ON DELETE CASCADE,
    night       date        NOT NULL,             -- the day when it began
    species_id  smallint    NOT NULL REFERENCES wildlife.species (id),
    guard       varchar(20) NOT NULL,             -- what stood in their way
    taken       smallint    NOT NULL,
    at          timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (building_id, night)
);

COMMIT;
