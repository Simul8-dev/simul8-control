// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Simul8:Control
// SPDX-License-Identifier: Apache-2.0

//! Service self-registration data for Simul8:Control.
//!
//! Output via `--print-registration`. `sentin8-cli vertical enroll` provisions
//! the platform rows from it. See `simul8/registry.md` and `DESIGN.md`.

use sentin8::registration::{
    AdminScope, AdminUi, AdminUiPage, M2mGrant, PgRole, PolicySetDecl, Registration, SqlMigration,
};

const PG_ROLES: &[PgRole] = &[PgRole {
    scope: "simul8:control:simulator:read,simul8:control:simulator:write",
    role: "simul8_control_service",
    bypass_rls: false,
    database: "simul8",
    cross_schema_grants: &[],
}];

const ADMIN_SCOPES: &[AdminScope] = &[
    AdminScope::Tuple("simul8:control:admin", "simul8:control:simulator:read"),
    AdminScope::Tuple("simul8:control:admin", "simul8:control:simulator:write"),
];

const ADMIN_UI_PAGES: &[AdminUiPage] = &[
    AdminUiPage {
        route: "overview",
        label: "Overview",
        ui_endpoint: "/v1/admin/ui/overview",
        data_endpoint: "/v1/admin/simulators",
        icon: "0xe899",
    },
    AdminUiPage {
        route: "simulators",
        label: "Simulators",
        ui_endpoint: "/v1/admin/ui/simulators",
        data_endpoint: "/v1/admin/simulators",
        icon: "0xe1a5",
    },
    AdminUiPage {
        route: "runs",
        label: "Message Log",
        ui_endpoint: "/v1/admin/ui/runs",
        data_endpoint: "/v1/admin/runs",
        icon: "0xe8b8",
    },
];

const SQL_1_INIT: &str = include_str!("../sql/init.sql");

/// The scope-mirror policy: action permits over the live effective scope set.
const POLICIES: &[PolicySetDecl] = &[PolicySetDecl {
    policy_set_name: "scope-mirror",
    description: "Action-granular scope permits for simul8:control over the live effective scope set.",
    policies: "permit(principal, action == Action:\"simul8:control:simulator:read\", resource) when { principal.scopes.contains(\"simul8:control:simulator:read\") };\npermit(principal, action == Action:\"simul8:control:simulator:read\", resource) when { principal.scopes.contains(\"simul8:control:admin\") };\npermit(principal, action == Action:\"simul8:control:simulator:write\", resource) when { principal.scopes.contains(\"simul8:control:simulator:write\") };\npermit(principal, action == Action:\"simul8:control:simulator:write\", resource) when { principal.scopes.contains(\"simul8:control:admin\") };",
    schema: None,
    mode: "enforced",
    default_enabled: true,
}];

const M2M_GRANTS: &[M2mGrant] = &[
    // Audit spill journal (the platform standard every service declares).
    M2mGrant {
        workload: "control-audit",
        scopes: &["sentin8:sys:audit:write"],
    },
    // Outbox relay: the shell-booted producer workload.
    M2mGrant {
        workload: "simul8:control",
        scopes: &["sentin8:bus:produce"],
    },
    M2mGrant {
        workload: "control",
        scopes: &["sentin8:bus:produce"],
    },
    // Policy hot-reload consumer.
    M2mGrant {
        workload: "simul8:control-policy",
        scopes: &["sentin8:bus:consume", "sentin8:stat:measure"],
    },
    M2mGrant {
        workload: "control-policy",
        scopes: &["sentin8:bus:consume", "sentin8:stat:measure"],
    },
    // Database-free HostContextResolver resolve workload.
    M2mGrant {
        workload: "simul8:control-tls",
        scopes: &["sentin8:sys:instances:read"],
    },
];

/// Print the registration JSON for the CLI.
///
/// # Errors
///
/// Propagates a serialization failure from the shared printer.
pub fn print(section: Option<String>) -> anyhow::Result<()> {
    #[cfg(not(test))]
    let dump: fn() -> serde_json::Value = crate::openapi::dump;
    #[cfg(test)]
    let dump: fn() -> serde_json::Value = || serde_json::Value::Null;

    let reg = Registration {
        service_type: "simul8:control",
        subdomain: "control",
        health_path: "/v1/health",
        exposure: "internal",
        admin_scopes: ADMIN_SCOPES,
        error_codes: &[],
        consent_providers: &[],
        consent_flows: &[],
        admin_ui: Some(AdminUi {
            label: "Simul8 Control",
            icon: "0xe899",
            service_flag: "simul8_control",
            pages: ADMIN_UI_PAGES,
        }),
        sql_migrations: vec![SqlMigration {
            version: 1,
            name: "init",
            sql: SQL_1_INIT,
        }],
        pg_roles: PG_ROLES,
        policies: POLICIES,
        relations: &[],
        event_triggers: &[],
        schedules: &[],
        audit_findings: None,
        service_actions: None,
        m2m_grants: Some(M2M_GRANTS),
        openapi_url: "/openapi.json",
        openapi: dump,
    };
    sentin8::registration::print_registration(section, &reg, dump)
}
