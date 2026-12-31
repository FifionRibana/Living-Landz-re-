-- The buildings, lot 3: where each one stands in its cell.
-- BACK UP THE DATABASE FIRST. Stop the server, run it once after 20261231_people_families.sql,
-- then start the new server: it chooses a place for the buildings that are already there.
-- It changes no other table. If it was already run, it changes nothing.
BEGIN;

DO $$ BEGIN
    IF to_regclass('buildings.building_cells') IS NOT NULL THEN
        RAISE EXCEPTION '20261231_building_cells.sql was already run: nothing to do';
    END IF;
END $$;

-- One line per building for now. A building on several cells will have several; that several
-- buildings share a cell depends only on the constraints of buildings_base.
CREATE TABLE buildings.building_cells (
    building_id bigint   NOT NULL REFERENCES buildings.buildings_base(id) ON DELETE CASCADE,
    cell_q      integer  NOT NULL,
    cell_r      integer  NOT NULL,
    x           real     NOT NULL,      -- the middle of its street side, in metres on the
    y           real     NOT NULL,      -- ground from the centre of the cell
    angle       real     NOT NULL,      -- of the street, in radians
    side        smallint NOT NULL CHECK (side IN (-1, 1)),        -- of the street it is on
    largest     smallint NOT NULL CHECK (largest BETWEEN 0 AND 3), -- 0: its main body alone
    PRIMARY KEY (building_id, cell_q, cell_r)
);
CREATE INDEX building_cells_by_cell ON buildings.building_cells (cell_q, cell_r);

COMMIT;
