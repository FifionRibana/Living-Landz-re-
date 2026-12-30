-- The people, lot 1: six statistics, skills measured in hours of practice, trades, masters.
-- BACK UP THE DATABASE FIRST: this file draws everyone's statistics again and drops the old
-- experience. Stop the server, run it once, then start the new server: its game-seed fills the
-- skills. If it was already run, it stops at once and changes nothing.
BEGIN;

DO $$ BEGIN
    IF EXISTS (SELECT FROM information_schema.tables
               WHERE table_schema = 'units' AND table_name = 'skill_families') THEN
        RAISE EXCEPTION '20261231_people.sql was already run: nothing to do';
    END IF;
END $$;

-- ---------- Statistics ----------
ALTER TABLE units.unit_base_stats RENAME COLUMN strength     TO vigor;
ALTER TABLE units.unit_base_stats RENAME COLUMN agility      TO dexterity;
ALTER TABLE units.unit_base_stats RENAME COLUMN wisdom       TO perception;
ALTER TABLE units.unit_base_stats RENAME COLUMN intelligence TO mind;
ALTER TABLE units.unit_base_stats RENAME COLUMN constitution TO will;
ALTER TABLE units.unit_base_stats RENAME COLUMN charisma     TO presence;

-- Everyone alive draws theirs, once: 4 to 18, 11 on average.
INSERT INTO units.unit_base_stats (unit_id)
SELECT id FROM units.units ON CONFLICT DO NOTHING;
UPDATE units.unit_base_stats SET
    vigor      = 4 + floor(random() * 8) + floor(random() * 8),
    dexterity  = 4 + floor(random() * 8) + floor(random() * 8),
    perception = 4 + floor(random() * 8) + floor(random() * 8),
    mind       = 4 + floor(random() * 8) + floor(random() * 8),
    will       = 4 + floor(random() * 8) + floor(random() * 8),
    presence   = 4 + floor(random() * 8) + floor(random() * 8);
-- A settler has at least 8 in vigor and will (16: settler).
UPDATE units.unit_base_stats s SET vigor = greatest(vigor, 8), will = greatest(will, 8)
FROM units.units u WHERE u.id = s.unit_id AND u.profession_id = 16;
-- The player's character is not drawn.
UPDATE units.unit_base_stats s
SET vigor = 11, dexterity = 11, perception = 11, mind = 11, will = 11, presence = 11
FROM units.units u WHERE u.id = s.unit_id AND u.is_lord;
-- The server always gives the six.
ALTER TABLE units.unit_base_stats
    ALTER COLUMN vigor DROP DEFAULT,      ALTER COLUMN dexterity DROP DEFAULT,
    ALTER COLUMN perception DROP DEFAULT, ALTER COLUMN mind DROP DEFAULT,
    ALTER COLUMN will DROP DEFAULT,       ALTER COLUMN presence DROP DEFAULT;

-- A year of life lasts sixteen real days. Those already here were 18 when they came.
ALTER TABLE units.units ADD COLUMN born_at timestamptz;
UPDATE units.units SET born_at = coalesce(created_at, now()) - interval '1 day' * 16 * 18;
ALTER TABLE units.units ALTER COLUMN born_at SET NOT NULL;

-- ---------- Skills and trades ----------
CREATE TABLE units.skill_families (
    id   smallint PRIMARY KEY,          -- its place on the wheel; 8 = in the middle
    slug varchar(64) NOT NULL UNIQUE,
    name varchar NOT NULL
);

ALTER TABLE units.skills
    ALTER COLUMN primary_stat DROP NOT NULL,                                -- of the old model
    ADD COLUMN family_id     smallint REFERENCES units.skill_families(id),  -- null: a basic gesture
    ADD COLUMN base_skill_id smallint REFERENCES units.skills(id),          -- the gesture it starts from
    ADD COLUMN stats         varchar[] NOT NULL DEFAULT '{}';               -- the main one first

CREATE TABLE units.skill_links (        -- both ways
    skill_a  smallint NOT NULL REFERENCES units.skills(id),
    skill_b  smallint NOT NULL REFERENCES units.skills(id),
    strength varchar(8) NOT NULL CHECK (strength IN ('strong', 'medium', 'weak')),
    PRIMARY KEY (skill_a, skill_b),
    CHECK (skill_a < skill_b)
);

ALTER TABLE units.professions
    ADD COLUMN main_skill_id   smallint REFERENCES units.skills(id),
    ADD COLUMN second_skill_id smallint REFERENCES units.skills(id);

-- The old skills keep their number and give up their name. game-seed completes the new ones.
UPDATE units.skills SET archived = true, slug = 'old_' || slug, name = 'Old ' || name;
INSERT INTO units.skills (id, slug, name) VALUES
    (90, 'digging', 'Digging'),
    (91, 'gathering', 'Gathering'),
    (92, 'building', 'Building'),
    (93, 'transforming', 'Transforming'),
    (94, 'defending', 'Defending'),
    (101, 'smithing', 'Smithing'),
    (102, 'smelting', 'Smelting'),
    (103, 'cooking', 'Cooking'),
    (104, 'jewelry', 'Jewelry'),
    (105, 'tailoring', 'Tailoring'),
    (106, 'luthiery', 'Luthiery'),
    (107, 'carpentry', 'Carpentry'),
    (108, 'masonry', 'Masonry'),
    (109, 'fortification', 'Fortification'),
    (110, 'meleeCombat', 'Melee combat'),
    (111, 'rangedCombat', 'Ranged combat'),
    (112, 'command', 'Command'),
    (113, 'exploration', 'Exploration'),
    (114, 'surveying', 'Surveying'),
    (115, 'navigation', 'Navigation'),
    (116, 'farming', 'Farming'),
    (117, 'lumberjacking', 'Lumberjacking'),
    (118, 'hunting', 'Hunting'),
    (119, 'husbandry', 'Husbandry'),
    (120, 'mining', 'Mining'),
    (121, 'earthworks', 'Earthworks'),
    (122, 'trade', 'Trade'),
    (123, 'administration', 'Administration'),
    (124, 'preaching', 'Preaching'),
    (125, 'medicine', 'Medicine'),
    (126, 'herbalism', 'Herbalism'),
    (127, 'writing', 'Writing'),
    (128, 'astrology', 'Astrology');

-- ---------- Practice ----------
-- Only hours are kept; the level is deduced from them.
ALTER TABLE units.unit_skills
    ADD COLUMN hours             double precision NOT NULL DEFAULT 0 CHECK (hours >= 0),
    ADD COLUMN best_hours        double precision NOT NULL DEFAULT 0,       -- for the floor of oblivion
    ADD COLUMN last_practiced_at timestamptz NOT NULL DEFAULT now();
INSERT INTO units.unit_skills (unit_id, skill_id, hours, best_hours)
SELECT unit_id, new.id, max(h), max(h)
FROM (SELECT unit_id, skill_id, 15000 * power(least(level, 20) / 20.0, 4) AS h
      FROM units.unit_skills) known
JOIN units.skills old ON old.id = known.skill_id
JOIN (VALUES
        ('meleeAttack', 'meleeCombat'),
        ('mining', 'mining'),
        ('lumberjacking', 'lumberjacking'),
        ('blacksmithing', 'smithing'),
        ('rangedAttack', 'rangedCombat'),
        ('fishing', 'gathering'),
        ('hunting', 'hunting'),
        ('crafting', 'transforming'),
        ('engineering', 'fortification'),
        ('alchemy', 'herbalism'),
        ('research', 'writing'),
        ('farming', 'farming'),
        ('cooking', 'cooking'),
        ('baking', 'cooking'),
        ('healing', 'medicine'),
        ('animalHandling', 'husbandry'),
        ('brewing', 'cooking'),
        ('trading', 'trade'),
        ('leadership', 'command'),
        ('persuasion', 'trade'),
        ('negotiation', 'trade')
) AS became(old_slug, new_slug) ON old.slug = 'old_' || became.old_slug
JOIN units.skills new ON new.slug = became.new_slug
GROUP BY unit_id, new.id;
DELETE FROM units.unit_skills WHERE skill_id < 90;
ALTER TABLE units.unit_skills DROP COLUMN xp, DROP COLUMN level;
-- A settler already knows the basic gestures: 24 hours, level 4.
INSERT INTO units.unit_skills (unit_id, skill_id, hours, best_hours)
SELECT u.id, s.id, 24, 24 FROM units.units u CROSS JOIN units.skills s
WHERE u.profession_id = 16 AND s.id BETWEEN 90 AND 94
ON CONFLICT (unit_id, skill_id) DO UPDATE
SET hours = greatest(units.unit_skills.hours, 24), best_hours = greatest(units.unit_skills.best_hours, 24);

CREATE TABLE units.unit_professions (   -- the trades of a life
    unit_id       bigint   NOT NULL REFERENCES units.units(id) ON DELETE CASCADE,
    profession_id smallint NOT NULL REFERENCES units.professions(id),
    started_at    timestamptz NOT NULL DEFAULT now(),
    ended_at      timestamptz,
    PRIMARY KEY (unit_id, started_at)
);
INSERT INTO units.unit_professions (unit_id, profession_id, started_at)
SELECT id, profession_id, coalesce(created_at, now()) FROM units.units WHERE profession_id <> 0;

CREATE TABLE units.mentorships (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    apprentice_id   bigint   NOT NULL REFERENCES units.units(id) ON DELETE CASCADE,
    master_id       bigint   REFERENCES units.units(id) ON DELETE SET NULL,
    master_name     varchar  NOT NULL,  -- outlives the master
    skill_id        smallint NOT NULL REFERENCES units.skills(id),
    master_presence smallint NOT NULL,
    master_level    real     NOT NULL,
    started_at      timestamptz NOT NULL DEFAULT now(),
    ended_at        timestamptz
);
CREATE UNIQUE INDEX one_master_at_a_time ON units.mentorships (apprentice_id) WHERE ended_at IS NULL;

-- ---------- Work ----------
ALTER TABLE resources.harvest_yields
    ADD COLUMN skill_id smallint REFERENCES units.skills(id);
-- Hours of work it stands for, before the factor of the development mode.
ALTER TABLE actions.scheduled_actions
    ADD COLUMN work_hours double precision NOT NULL DEFAULT 0;

COMMIT;
