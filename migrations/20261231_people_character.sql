-- The people, lot 3: traits, afflictions, virtues and the story of each life.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_people_needs.sql, then
-- start the new server: its game-seed completes the traits. If it was already run, it changes
-- nothing.
BEGIN;

DO $$ BEGIN
    IF to_regclass('units.traits') IS NOT NULL THEN
        RAISE EXCEPTION '20261231_people_character.sql was already run: nothing to do';
    END IF;
    IF to_regclass('units.needs') IS NULL THEN
        RAISE EXCEPTION 'Run 20261231_people_needs.sql first';
    END IF;
END $$;

-- ---------- Traits ----------
CREATE TABLE units.traits (
    id           smallint PRIMARY KEY,
    slug         varchar(64) NOT NULL UNIQUE,
    kind         varchar(12) NOT NULL CHECK (kind IN ('trait', 'affliction', 'virtue')),
    name         varchar NOT NULL,
    cure_need_id smallint REFERENCES units.needs(id)        -- the places of this need cure it
);

CREATE TABLE units.unit_traits (
    unit_id        bigint   NOT NULL REFERENCES units.units(id) ON DELETE CASCADE,
    trait_id       smallint NOT NULL REFERENCES units.traits(id),
    acquired_at    timestamptz NOT NULL DEFAULT now(),
    inherited_from bigint REFERENCES units.units(id) ON DELETE SET NULL,
    cured          double precision NOT NULL DEFAULT 0,     -- of an affliction: from 0 to 1, then it goes
    PRIMARY KEY (unit_id, trait_id)
);

ALTER TABLE units.unit_derived_stats
    ADD COLUMN crisis_days double precision NOT NULL DEFAULT 0, -- at 80 of stress or more, not yet drawn
    ADD COLUMN task_since  timestamptz;                         -- the same task, again and again

-- Those already here draw one or two traits, once. The player's character has none.
INSERT INTO units.traits (id, slug, kind, name)
SELECT id, slug, 'trait', slug FROM unnest(ARRAY[
    'brave', 'lazy', 'curious', 'stubborn', 'sociable', 'solitary', 'glutton', 'sober', 'patient',
    'carrying_voice', 'hardy', 'frail', 'meticulous', 'homesick']) WITH ORDINALITY AS t(slug, id);
INSERT INTO units.unit_traits (unit_id, trait_id)
SELECT u.id, t.id FROM units.units u CROSS JOIN LATERAL (
    SELECT id FROM units.traits WHERE u.id IS NOT NULL
    ORDER BY random() LIMIT 1 + floor(random() * 2)::int) t
WHERE NOT u.is_lord;
-- Nobody has both of two opposites.
DELETE FROM units.unit_traits a
USING units.unit_traits b, units.traits ta, units.traits tb
WHERE a.unit_id = b.unit_id AND ta.id = a.trait_id AND tb.id = b.trait_id
  AND (ta.slug, tb.slug) IN (('solitary', 'sociable'), ('sober', 'glutton'), ('frail', 'hardy'));

-- ---------- The story of each life ----------
CREATE TABLE units.life_events (
    id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    unit_id bigint NOT NULL REFERENCES units.units(id) ON DELETE CASCADE,
    at      timestamptz NOT NULL DEFAULT now(),
    kind    varchar(32) NOT NULL,       -- arrival, trade, masterpiece, crisis, cured
    data    jsonb NOT NULL DEFAULT '{}'
);
CREATE INDEX life_events_by_unit ON units.life_events (unit_id, at DESC);

CREATE FUNCTION units.life_is_not_rewritten() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'units.life_events is never modified';
END $$;
CREATE TRIGGER life_is_not_rewritten BEFORE UPDATE ON units.life_events
    FOR EACH ROW EXECUTE FUNCTION units.life_is_not_rewritten();

-- What is known of those already here.
INSERT INTO units.life_events (unit_id, at, kind)
SELECT id, coalesce(created_at, now()), 'arrival' FROM units.units ORDER BY id;
INSERT INTO units.life_events (unit_id, at, kind, data)
SELECT unit_id, started_at, 'trade', jsonb_build_object('profession_id', profession_id)
FROM units.unit_professions ORDER BY started_at;

COMMIT;
