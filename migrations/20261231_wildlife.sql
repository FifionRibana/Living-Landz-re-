-- Wild animals, lot 1: the species, how many of each a zone holds, and its herds.
-- It only adds three empty tables: nothing that exists changes.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_farm_work.sql, then
-- start the new server: game-seed fills wildlife.species. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regnamespace('wildlife') IS NOT NULL THEN
        RAISE EXCEPTION '20261231_wildlife.sql was already run: nothing to do';
    END IF;
END $$;

CREATE SCHEMA wildlife;

-- The wild animals, filled by game-seed from tools/game_seed/data/betes.json.
CREATE TABLE wildlife.species (
    id       smallint PRIMARY KEY,
    slug     varchar(64) NOT NULL UNIQUE,
    params   jsonb NOT NULL,        -- its row of betes.json: read when the server starts
    archived boolean NOT NULL DEFAULT false
);

-- A zone is a square of 24 x 24 cells. Without a row, a species is as many as the land feeds.
CREATE TABLE wildlife.populations (
    zone_x      integer  NOT NULL,
    zone_y      integer  NOT NULL,
    species_id  smallint NOT NULL REFERENCES wildlife.species(id),
    count       double precision NOT NULL CHECK (count >= 0),
    computed_on date     NOT NULL DEFAULT current_date, -- right on that day: the next ones are
                                    -- counted when the zone opens
    PRIMARY KEY (zone_x, zone_y, species_id)
);

-- The herds live in the memory of the server. They are written to come back after a restart.
CREATE TABLE wildlife.herds (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    species_id smallint NOT NULL REFERENCES wildlife.species(id),
    count      smallint NOT NULL CHECK (count > 0),
    zone_x     integer  NOT NULL,
    zone_y     integer  NOT NULL,
    cell_q     integer  NOT NULL,
    cell_r     integer  NOT NULL,
    den_q      integer  NOT NULL,
    den_r      integer  NOT NULL,
    hunger     double precision NOT NULL DEFAULT 0.3 CHECK (hunger BETWEEN 0 AND 1),
    avoids     jsonb    NOT NULL DEFAULT '[]',  -- [{"q":, "r":, "until":}]: where it was chased
    trace      jsonb    NOT NULL DEFAULT '[]',  -- [{"q":, "r":}]: its last twelve cells
    saved_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX herds_by_zone ON wildlife.herds (zone_x, zone_y);

COMMIT;
