-- Quality and wear, lot 4: food goes bad, slower in a good building, and rots into manure.
-- Nothing is lost: what is there now is as fresh as it was, and goes bad from now on.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after
-- 20261231_repair_and_upkeep.sql, then start the new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF EXISTS (SELECT FROM information_schema.columns WHERE table_schema = 'resources'
               AND table_name = 'items' AND column_name = 'keeps_as') THEN
        RAISE EXCEPTION '20261231_freshness.sql was already run: nothing to do';
    END IF;
END $$;

-- Filled by game-seed when the server starts, with the new rates of wheat, vegetables and apples.
ALTER TABLE resources.items ADD COLUMN keeps_as varchar(16)
    CHECK (keeps_as IN ('grain', 'legume', 'viande', 'poisson', 'laitage'));
COMMENT ON COLUMN resources.items.keeps_as IS
    'The group that a granary or an ice house keeps better; empty: like most goods';

-- Nothing went bad until today: the time before does not count.
UPDATE resources.item_instances x SET computed_at = now()
FROM resources.items i WHERE i.id = x.item_id AND (i.is_perishable OR i.slug = 'wheat');

COMMIT;
