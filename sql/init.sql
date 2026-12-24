-- Simul8:Control schema - the control plane (design reference:
-- design/sentin8-simul8-simulators-design.md sections 4-5; this file is the
-- SQL truth for it).
--
-- Schema `control`, database `simul8`, role `simul8_control_service`
-- (bypass_rls: false). Every tenant table carries ENABLE + FORCE ROW LEVEL
-- SECURITY with the platform tenant predicate
-- (sentin8_context_initialized() AND env_id = sentin8_current_env_id()).

CREATE SCHEMA IF NOT EXISTS control;

-- The simulator registry: one row per (env, simulator).
CREATE TABLE IF NOT EXISTS control.simulators (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          uuid NOT NULL,
    family          text NOT NULL,
    simulator       text NOT NULL,
    enabled         boolean NOT NULL DEFAULT false,
    active_scenario text,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (env_id, simulator)
);
CREATE INDEX IF NOT EXISTS idx_control_simulators_env
    ON control.simulators (env_id, family, simulator);

-- The scenario registry: a named deterministic script per simulator.
CREATE TABLE IF NOT EXISTS control.scenarios (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          uuid NOT NULL,
    family          text NOT NULL,
    simulator       text NOT NULL,
    name            text NOT NULL,
    description     text NOT NULL DEFAULT '',
    script          jsonb NOT NULL DEFAULT '{}',
    active          boolean NOT NULL DEFAULT false,
    activated_at    timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (env_id, simulator, name)
);

-- The recorded interaction log (the message log).
CREATE TABLE IF NOT EXISTS control.runs (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          uuid NOT NULL,
    simulator       text NOT NULL,
    scenario        text,
    request         jsonb NOT NULL DEFAULT '{}',
    response        jsonb NOT NULL DEFAULT '{}',
    outcome         text NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_control_runs_env_created
    ON control.runs (env_id, created_at DESC);

-- The seeded world: synthetic entities per environment.
CREATE TABLE IF NOT EXISTS control.seeds (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          uuid NOT NULL,
    kind            text NOT NULL,
    row             jsonb NOT NULL DEFAULT '{}',
    created_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_control_seeds_env_kind
    ON control.seeds (env_id, kind);

-- The simulated clock: one row per environment.
CREATE TABLE IF NOT EXISTS control.clock (
    env_id          uuid PRIMARY KEY,
    simulated_now   timestamptz NOT NULL DEFAULT now(),
    offset_seconds  bigint NOT NULL DEFAULT 0,
    updated_at      timestamptz NOT NULL DEFAULT now()
);

-- The per-environment opt-in (design 4.5): one row per (env, family) holding the
-- provider configuration the operator entered - the same shape the environment
-- already configures for the real outside party - and the enable switch.
-- An environment with no row uses the real party or fails exactly as today.
CREATE TABLE IF NOT EXISTS control.env_provider_configs (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          uuid NOT NULL,
    family          text NOT NULL,
    provider_kind   text NOT NULL,
    provider_config jsonb NOT NULL DEFAULT '{}',
    enabled         boolean NOT NULL DEFAULT false,
    configured_at   timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (env_id, family)
);
CREATE INDEX IF NOT EXISTS idx_control_env_provider_configs_env
    ON control.env_provider_configs (env_id, family);

-- Producer tables (DBX §6.7 outbox, §6.8 audit journal).
CREATE TABLE IF NOT EXISTS control.outbox (
    id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id              uuid NOT NULL,
    event_type          text NOT NULL,
    stream_family       text NOT NULL,
    payload             jsonb NOT NULL,
    publisher_id_token  text,
    publisher_subject   text,
    relayed             boolean NOT NULL DEFAULT false,
    relayed_at          timestamptz,
    relay_attempts      int NOT NULL DEFAULT 0,
    next_retry_at       timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_control_outbox_unrelayed
    ON control.outbox (created_at) WHERE relayed = false;

CREATE TABLE IF NOT EXISTS control.audit_journal (
    id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id               uuid NOT NULL,
    action               text NOT NULL,
    target_resource_type text,
    target_resource_id   text,
    actor_user_id        text,
    actor_subject_type   text,
    severity             text NOT NULL DEFAULT 'info',
    correlation_id       text,
    before_state         jsonb,
    after_state          jsonb,
    details              jsonb,
    pushed               boolean NOT NULL DEFAULT false,
    pushed_at            timestamptz,
    created_at           timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_control_audit_journal_unpushed
    ON control.audit_journal (created_at) WHERE pushed = false;

-- Tenant isolation: RLS on every tenant table (the platform contract).
DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'simulators', 'scenarios', 'runs', 'seeds', 'env_provider_configs'
    ] LOOP
        EXECUTE format('ALTER TABLE control.%I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE control.%I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS %I_dml ON control.%I', t, t);
        EXECUTE format(
            'CREATE POLICY %I_dml ON control.%I '
            'USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id()) '
            'WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id())',
            t, t);
    END LOOP;
END $$;

-- Clock is env-scoped on env_id (the primary key).
ALTER TABLE control.clock ENABLE ROW LEVEL SECURITY;
ALTER TABLE control.clock FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS clock_dml ON control.clock;
CREATE POLICY clock_dml ON control.clock
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

-- Outbox: split policies (select/update for the relay, insert for writers).
ALTER TABLE control.outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE control.outbox FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS outbox_select ON control.outbox;
CREATE POLICY outbox_select ON control.outbox FOR SELECT
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
DROP POLICY IF EXISTS outbox_insert ON control.outbox;
CREATE POLICY outbox_insert ON control.outbox FOR INSERT
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
DROP POLICY IF EXISTS outbox_update ON control.outbox;
CREATE POLICY outbox_update ON control.outbox FOR UPDATE
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

-- Audit journal: one DML policy, same predicate.
ALTER TABLE control.audit_journal ENABLE ROW LEVEL SECURITY;
ALTER TABLE control.audit_journal FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS audit_journal_dml ON control.audit_journal;
CREATE POLICY audit_journal_dml ON control.audit_journal
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

-- Outbox relay notify. The channel is LEAF-derived: the shell spawns the
-- relay listening on `{leaf}_outbox_changed` (`control_outbox_changed` for
-- the `control` leaf of `simul8:control`).
CREATE OR REPLACE FUNCTION control.control_notify_outbox() RETURNS TRIGGER
LANGUAGE plpgsql AS $fn$
BEGIN
    PERFORM pg_notify('control_outbox_changed', NEW.id::text);
    RETURN NEW;
END;
$fn$;

DROP TRIGGER IF EXISTS control_outbox_notify ON control.outbox;
CREATE TRIGGER control_outbox_notify AFTER INSERT ON control.outbox
    FOR EACH ROW EXECUTE FUNCTION control.control_notify_outbox();

-- Per-service role grants (dynamic: no-ops until the role exists).
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'simul8_control_service') THEN
        EXECUTE 'ALTER ROLE simul8_control_service SET search_path = control, simul8, public';
        EXECUTE 'GRANT USAGE ON SCHEMA control TO simul8_control_service';
        EXECUTE 'GRANT SELECT, INSERT, UPDATE, DELETE ON '
             || 'control.simulators, control.scenarios, control.runs, control.seeds, '
             || 'control.clock, control.env_provider_configs, control.outbox '
             || 'TO simul8_control_service';
        EXECUTE 'GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA control TO simul8_control_service';
        EXECUTE 'GRANT SELECT, INSERT ON control.audit_journal TO simul8_control_service';
        EXECUTE 'GRANT UPDATE (pushed, pushed_at) ON control.audit_journal TO simul8_control_service';
    END IF;
END $$;
