-- Combat, lot 2: what people do when nobody chooses for them, their wounds, and the fights.
-- It only adds a schema, `combat`, with five empty tables: nothing that exists changes.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20270102_wildlife_deeds.sql, then
-- start the new server. It is all done, or nothing is.
BEGIN;

DO $$ BEGIN
    IF to_regclass('combat.fights') IS NOT NULL THEN
        RAISE EXCEPTION '20270103_combat.sql was already run: nothing to do';
    END IF;
END $$;

CREATE SCHEMA combat;

-- Without a row: defensive, with the best reaction for them.
CREATE TABLE combat.stances (
    unit_id  bigint      PRIMARY KEY REFERENCES units.units (id) ON DELETE CASCADE,
    posture  varchar(24) NOT NULL DEFAULT 'defensive'
        CHECK (posture IN ('aggressive', 'defensive', 'cautious', 'protector')),
    reaction varchar(24) CHECK (reaction IN ('dodge', 'parry', 'brace', 'counter'))
);

-- One at most is open for each person: a worse one ends the former.
CREATE TABLE combat.wounds (
    id        bigint           GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    unit_id   bigint           NOT NULL REFERENCES units.units (id) ON DELETE CASCADE,
    severity  varchar(8)       NOT NULL CHECK (severity IN ('light', 'medium', 'severe')),
    lost      double precision NOT NULL CHECK (lost BETWEEN 0 AND 1), -- of the life; it comes back as it heals
    cause     varchar(64)      NOT NULL,                              -- wolf, bear, duel, battle…
    got_at    timestamptz      NOT NULL DEFAULT now(),
    heals_at  timestamptz      NOT NULL,
    healed_by bigint           REFERENCES units.units (id) ON DELETE SET NULL,
    CHECK (heals_at > got_at)
);
CREATE INDEX wounds_open ON combat.wounds (unit_id, heals_at);

CREATE TABLE combat.fights (
    id         bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind       varchar(12) NOT NULL CHECK (kind IN ('beast', 'duel', 'skirmish', 'battle')),
    player_id  bigint      NOT NULL REFERENCES game.players (id) ON DELETE CASCADE,
    seed       bigint      NOT NULL,
    cell_q     integer     NOT NULL,
    cell_r     integer     NOT NULL,
    turn       integer     NOT NULL DEFAULT 0,
    state      jsonb,                                -- at the end of the last turn; nothing once it is over
    result     jsonb,                                -- the report, as the player reads it
    told       boolean     NOT NULL DEFAULT false,   -- whether the player has read it
    started_at timestamptz NOT NULL DEFAULT now(),
    ended_at   timestamptz,
    CHECK ((ended_at IS NULL) = (state IS NOT NULL))
);
CREATE INDEX fights_running ON combat.fights (id) WHERE ended_at IS NULL;
CREATE INDEX fights_untold ON combat.fights (player_id) WHERE NOT told;

-- The log, a row for each turn.
CREATE TABLE combat.turns (
    fight_id bigint  NOT NULL REFERENCES combat.fights (id) ON DELETE CASCADE,
    turn     integer NOT NULL,
    orders   jsonb   NOT NULL,                       -- those that a player gave
    events   jsonb   NOT NULL,
    PRIMARY KEY (fight_id, turn)
);

CREATE TABLE combat.fighters (
    fight_id bigint      NOT NULL REFERENCES combat.fights (id) ON DELETE CASCADE,
    unit_id  bigint      NOT NULL REFERENCES units.units (id) ON DELETE CASCADE,
    side     smallint    NOT NULL,
    -- Nothing while they fight. Stopped: the server could not finish it.
    outcome  varchar(12) CHECK (outcome IN ('won', 'lost', 'fled', 'down', 'dead', 'stopped')),
    PRIMARY KEY (fight_id, unit_id)
);
CREATE INDEX fighters_by_unit ON combat.fighters (unit_id);
-- Nobody is in two fights at once.
CREATE UNIQUE INDEX fighters_busy ON combat.fighters (unit_id) WHERE outcome IS NULL;

COMMIT;
