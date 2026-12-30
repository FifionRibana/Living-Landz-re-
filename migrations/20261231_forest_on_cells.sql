-- The trees leave the buildings: the forest is on the cells (20261230_tree_species.sql, to
-- run first). Safe to run again. What people built does not change.
-- Run it with the server stopped, then start the new server once with --plant, which plants
-- the cells already known.
BEGIN;

DELETE FROM buildings.buildings_base
    WHERE building_type_id IN (2000, 2001, 2002)
       OR category_id = 1;
DROP TABLE IF EXISTS buildings.trees;

DELETE FROM game.translations
    WHERE entity_type = 'building_type' AND entity_id IN (2000, 2001, 2002);
DELETE FROM buildings.building_types WHERE id IN (2000, 2001, 2002) OR category_id = 1;
DELETE FROM buildings.building_specific_types WHERE id = 1;
DELETE FROM buildings.building_categories WHERE id = 1;

COMMIT;
