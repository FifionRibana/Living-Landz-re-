-- The tree species, and the forest of a cell. Safe to run again.
-- Run it BEFORE game-seed, which fills tree_types and biome_tree_weights from trees.json.
-- The forest belongs to the cell, not to a building.
BEGIN;

-- A species is more than a name.
ALTER TABLE buildings.tree_types
    ADD COLUMN IF NOT EXISTS slug       varchar(64) UNIQUE,
    ADD COLUMN IF NOT EXISTS height_m   real     NOT NULL DEFAULT 20 CHECK (height_m > 0),
    ADD COLUMN IF NOT EXISTS evergreen  boolean  NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS wild       boolean  NOT NULL DEFAULT true,   -- grows by itself
    ADD COLUMN IF NOT EXISTS orchard    boolean  NOT NULL DEFAULT false,  -- can be planted in an orchard
    ADD COLUMN IF NOT EXISTS temp_min_c smallint NOT NULL DEFAULT 0,      -- mean over the year
    ADD COLUMN IF NOT EXISTS temp_max_c smallint NOT NULL DEFAULT 20,
    ADD COLUMN IF NOT EXISTS water      varchar(8) NOT NULL DEFAULT 'any'
        CHECK (water IN ('any', 'likes', 'bank', 'coast'));

-- Which species grows in which biome, and how much.
CREATE TABLE IF NOT EXISTS buildings.biome_tree_weights (
    biome_id     smallint NOT NULL REFERENCES terrain.biome_types(id),
    tree_type_id smallint NOT NULL REFERENCES buildings.tree_types(id),
    weight       real     NOT NULL CHECK (weight > 0),
    PRIMARY KEY (biome_id, tree_type_id)
);

-- The forest of a cell: a main species, two others, a density and an age in years.
-- No main species: no forest.
ALTER TABLE terrain.cells
    ADD COLUMN IF NOT EXISTS tree_type_id   smallint REFERENCES buildings.tree_types(id),
    ADD COLUMN IF NOT EXISTS companion_1_id smallint REFERENCES buildings.tree_types(id),
    ADD COLUMN IF NOT EXISTS companion_2_id smallint REFERENCES buildings.tree_types(id),
    ADD COLUMN IF NOT EXISTS tree_density   real     CHECK (tree_density BETWEEN 0 AND 1),
    ADD COLUMN IF NOT EXISTS tree_age       smallint CHECK (tree_age >= 0);

COMMIT;
