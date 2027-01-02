-- Combat, lot 4: the groups that people fight in, with their officer.
-- It only adds two empty tables to the schema `combat`: nothing that exists changes.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20270104_duels.sql, then start the
-- new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM information_schema.columns
                   WHERE table_schema = 'combat' AND table_name = 'fights' AND column_name = 'rival_id') THEN
        RAISE EXCEPTION '20270104_duels.sql has to be run first';
    END IF;
    IF to_regclass('combat.groups') IS NOT NULL THEN
        RAISE EXCEPTION '20270105_groups.sql was already run: nothing to do';
    END IF;
END $$;

CREATE TABLE combat.groups (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    player_id  bigint NOT NULL REFERENCES game.players (id) ON DELETE CASCADE,
    -- One of its members. Nothing: it fights without an officer, and badly.
    officer_id bigint REFERENCES units.units (id) ON DELETE SET NULL
);
CREATE INDEX groups_by_player ON combat.groups (player_id);

-- Nobody is in two groups.
CREATE TABLE combat.group_members (
    unit_id  bigint PRIMARY KEY REFERENCES units.units (id) ON DELETE CASCADE,
    group_id bigint NOT NULL REFERENCES combat.groups (id) ON DELETE CASCADE
);
CREATE INDEX group_members_by_group ON combat.group_members (group_id);

COMMIT;
