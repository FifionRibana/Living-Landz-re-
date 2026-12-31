-- Fields and orchards, lot 3: people plough, sow, tend and harvest, sent by their farm.
-- It only adds an empty table and a kind of work: nothing that exists changes.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_fields.sql, then start
-- the new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regclass('actions.farm_actions') IS NOT NULL THEN
        RAISE EXCEPTION '20261231_farm_work.sql was already run: nothing to do';
    END IF;
END $$;

INSERT INTO actions.action_types (id, name) VALUES (10, 'Farm') ON CONFLICT DO NOTHING;
INSERT INTO actions.action_specific_types (id, name) VALUES (9, 'Farm') ON CONFLICT DO NOTHING;

-- The action stands on the cell of the farm, and this is the field it is about.
CREATE TABLE actions.farm_actions (
    action_id bigint      PRIMARY KEY REFERENCES actions.scheduled_actions (id) ON DELETE CASCADE,
    cell_q    integer     NOT NULL,
    cell_r    integer     NOT NULL,
    task      varchar(16) NOT NULL CHECK (task IN ('plough', 'sow', 'care', 'harvest'))
);

COMMIT;
