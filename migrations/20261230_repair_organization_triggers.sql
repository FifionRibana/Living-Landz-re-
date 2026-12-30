-- Two repairs of the triggers on organizations. The server runs this file at every start, so it
-- must be safe to run again.

-- The population was replaced by the number of members each time one came or left. The members are
-- the few people with a name; the population counts everyone, and only the server changes it.
DROP FUNCTION IF EXISTS organizations.update_organization_population() CASCADE;

-- No charge could be given: PostgreSQL has no max(boolean). Only that line changes.
CREATE OR REPLACE FUNCTION organizations.validate_officer_role() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
    org_type_id SMALLINT;
    is_compatible BOOLEAN;
    is_leader_role BOOLEAN;
    current_leader_count INT;
    is_member BOOLEAN;
    is_leader BOOLEAN;
BEGIN
    -- Get organization type
    SELECT organization_type_id INTO org_type_id
    FROM organizations.organizations
    WHERE id = NEW.organization_id;
    -- Check if unit is a member or the leader
    SELECT EXISTS (
        SELECT 1 FROM organizations.members
        WHERE organization_id = NEW.organization_id
        AND unit_id = NEW.unit_id
        AND membership_status = 'active'
    ) INTO is_member;
    SELECT EXISTS (
        SELECT 1 FROM organizations.organizations
        WHERE id = NEW.organization_id
        AND leader_unit_id = NEW.unit_id
    ) INTO is_leader;
    IF NOT (is_member OR is_leader) THEN
        RAISE EXCEPTION 'Unit must be a member or leader of the organization before becoming an officer';
    END IF;
    -- Check if role is compatible with organization type
    SELECT
        COUNT(*) > 0,
        COALESCE(bool_or(orc.is_leader_role), false)
    INTO is_compatible, is_leader_role
    FROM organizations.organization_role_compatibility orc
    WHERE orc.organization_type_id = org_type_id
    AND orc.role_type_id = NEW.role_type_id;
    IF NOT is_compatible THEN
        RAISE EXCEPTION 'Role type % is not compatible with this organization type', NEW.role_type_id;
    END IF;
    -- If this is a leader role, ensure there's only one leader
    IF is_leader_role THEN
        SELECT COUNT(*) INTO current_leader_count
        FROM organizations.officers o
        JOIN organizations.organization_role_compatibility orc
            ON orc.role_type_id = o.role_type_id
            AND orc.organization_type_id = org_type_id
        WHERE o.organization_id = NEW.organization_id
        AND orc.is_leader_role = true
        AND (TG_OP = 'INSERT' OR o.id != NEW.id);
        IF current_leader_count > 0 THEN
            RAISE EXCEPTION 'Organization already has a leader';
        END IF;
        -- Update the organization's leader_unit_id
        UPDATE organizations.organizations
        SET leader_unit_id = NEW.unit_id
        WHERE id = NEW.organization_id;
    END IF;
    RETURN NEW;
END;
$$;
