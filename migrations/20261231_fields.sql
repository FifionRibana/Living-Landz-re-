-- Fields and orchards, lot 1: what can be grown, and the cells where it is.
-- It only adds two empty tables: nothing that exists changes.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_freshness.sql, then
-- start the new server: game-seed fills farming.crops. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regnamespace('farming') IS NOT NULL THEN
        RAISE EXCEPTION '20261231_fields.sql was already run: nothing to do';
    END IF;
END $$;

CREATE SCHEMA farming;

-- Crops and orchards, filled by game-seed from tools/game_seed/data/cultures.json.
CREATE TABLE farming.crops (
    id       smallint PRIMARY KEY CHECK (id > 0),       -- 0 is a rest, in a rotation
    slug     varchar(64) NOT NULL UNIQUE,
    kind     varchar(16) NOT NULL
             CHECK (kind IN ('cereal', 'fibre', 'fine', 'table', 'fodder', 'orchard')),
    item_id  integer NOT NULL REFERENCES resources.items(id),
    params   jsonb NOT NULL,        -- temperatures, water, yield, work, drawing: read when the
                                    -- server starts, never looked for in SQL
    archived boolean NOT NULL DEFAULT false
);

-- A field is not a building (GDD v3, 14.7): one row for each cultivated cell.
CREATE TABLE farming.fields (
    cell_q       integer  NOT NULL,
    cell_r       integer  NOT NULL,
    chunk_x      integer  NOT NULL,
    chunk_y      integer  NOT NULL,
    crop_id      smallint REFERENCES farming.crops(id),   -- empty: at rest
    farm_id      bigint   REFERENCES buildings.buildings_base(id) ON DELETE SET NULL,
    row_angle    smallint NOT NULL CHECK (row_angle BETWEEN 0 AND 179), -- in whole degrees: two
                                    -- cells are of the same field with the same crop and angle
    state        varchar(16) NOT NULL DEFAULT 'marked'
                 CHECK (state IN ('marked', 'ploughed', 'sown', 'cut', 'frozen')),
    growth       double precision NOT NULL DEFAULT 0 CHECK (growth BETWEEN 0 AND 1),
    care         double precision NOT NULL DEFAULT 0 CHECK (care BETWEEN 0 AND 1),
    fertility    double precision NOT NULL CHECK (fertility BETWEEN 0 AND 100),
    waiting_days double precision NOT NULL DEFAULT 0 CHECK (waiting_days >= 0), -- since it is
                                    -- ripe; for an orchard, since it was last picked
    age_days     double precision NOT NULL DEFAULT 0 CHECK (age_days >= 0),     -- of an orchard
    computed_at  timestamptz NOT NULL DEFAULT now(),      -- growth, fertility and days were right
                                    -- then: the rest is computed
    rotation     smallint[] NOT NULL DEFAULT '{}',        -- what to grow next, in order; 0 = rest
    PRIMARY KEY (cell_q, cell_r)
);
CREATE INDEX fields_by_chunk ON farming.fields (chunk_x, chunk_y);
CREATE INDEX fields_by_farm  ON farming.fields (farm_id);

COMMIT;
