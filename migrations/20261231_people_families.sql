-- The people, lot 6: age and families.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_people_character.sql,
-- then start the new server. It changes nobody. If it was already run, it changes nothing.
BEGIN;

DO $$ BEGIN
    IF EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'units'
               AND table_name = 'units' AND column_name = 'died_at') THEN
        RAISE EXCEPTION '20261231_people_families.sql was already run: nothing to do';
    END IF;
    IF to_regclass('units.unit_traits') IS NULL THEN
        RAISE EXCEPTION 'Run 20261231_people_character.sql first';
    END IF;
END $$;

ALTER TABLE units.units
    ADD COLUMN died_at    timestamptz,          -- the dead stay, for their families and apprentices
    ADD COLUMN mother_id  bigint REFERENCES units.units(id) ON DELETE SET NULL,
    ADD COLUMN father_id  bigint REFERENCES units.units(id) ON DELETE SET NULL,
    ADD COLUMN partner_id bigint REFERENCES units.units(id) ON DELETE SET NULL,
    -- Children and the dead stand nowhere on the map.
    ALTER COLUMN current_cell_q  DROP NOT NULL,
    ALTER COLUMN current_cell_r  DROP NOT NULL,
    ALTER COLUMN current_chunk_x DROP NOT NULL,
    ALTER COLUMN current_chunk_y DROP NOT NULL;
CREATE INDEX units_alive ON units.units (id) WHERE died_at IS NULL;
CREATE INDEX units_by_mother ON units.units (mother_id) WHERE mother_id IS NOT NULL;
CREATE INDEX units_by_father ON units.units (father_id) WHERE father_id IS NOT NULL;
CREATE INDEX units_by_partner ON units.units (partner_id) WHERE partner_id IS NOT NULL;

COMMIT;
