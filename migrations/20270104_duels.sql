-- Combat, lot 3: a duel has two players, and each of them learns its end.
-- It only adds two columns to `combat.fights`: no row changes.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20270103_combat.sql, then start the
-- new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regclass('combat.fights') IS NULL THEN
        RAISE EXCEPTION '20270103_combat.sql has to be run first';
    END IF;
    IF EXISTS (SELECT FROM information_schema.columns
               WHERE table_schema = 'combat' AND table_name = 'fights' AND column_name = 'rival_id') THEN
        RAISE EXCEPTION '20270104_duels.sql was already run: nothing to do';
    END IF;
END $$;

ALTER TABLE combat.fights
    -- The player on the other side, who was challenged.
    ADD COLUMN rival_id   bigint REFERENCES game.players (id) ON DELETE CASCADE,
    ADD COLUMN rival_told boolean NOT NULL DEFAULT false,
    ADD CHECK (kind <> 'duel' OR rival_id IS NOT NULL);
CREATE INDEX fights_untold_to_rival ON combat.fights (rival_id) WHERE rival_id IS NOT NULL AND NOT rival_told;

COMMIT;
