// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Simul8:Control
// SPDX-License-Identifier: Apache-2.0

//! Axum state construction and the router (`simul8/DESIGN.md` §2.1).

use std::collections::HashMap;
use std::sync::Arc;

use axum::routing::{get, post};

use simul8::runtime::{SimulatorConfig, SimulatorState};

/// The simulator ids this family owns.
pub const SIMULATORS: &[&str] = &["scenario", "clock", "seed", "log"];

/// The schema this family owns.
pub const SCHEMA: &str = "control";

/// Build the service state inside the shell's `with_state` closure.
///
/// # Errors
///
/// Returns the error from any boot step the shell surfaces.
pub async fn build_state(core: sentin8::shell::ServiceCore) -> anyhow::Result<SimulatorState> {
    let workload_registry =
        match sentin8::auth::workload_registry::WorkloadMap::boot_load("simul8:control").await {
            Ok(map) => map,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "simul8-control: workload registry unavailable at boot - \
                     certificate-workload calls fail closed until the next boot"
                );
                sentin8::auth::workload_registry::WorkloadMap::boot_load_empty("simul8:control")
            }
        };

    Ok(SimulatorState {
        config: Arc::new(SimulatorConfig::new(
            "simul8:control",
            simul8::contracts::SimulatorFamily::Control,
            SIMULATORS,
            SCHEMA,
        )),
        pool: core.pool.clone(),
        shell_config: core.config.clone(),
        workload_registry,
        policy: core.admin.policy.clone(),
        admin: core.admin.clone(),
        scenarios: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
        opt_ins: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
    })
}

/// Add this service's routes onto the shell-provided router.
pub fn routes(
    router: axum::Router<SimulatorState>,
) -> axum::Router<SimulatorState> {
    let router = simul8::runtime::management_routes(router)
        .route("/v1/health", get(crate::handlers::health))
        .route("/v1/clock", get(crate::handlers::get_clock))
        .route("/v1/clock/advance", post(crate::handlers::advance_clock))
        .route(
            "/v1/scenarios",
            get(crate::handlers::list_scenarios).post(crate::handlers::create_scenario),
        )
        .route(
            "/v1/seeds",
            get(crate::handlers::list_seeds).post(crate::handlers::create_seed),
        )
        .route(
            "/v1/simulators",
            post(crate::handlers::register_simulator),
        )
        .route(
            "/v1/provider-configs",
            get(crate::handlers::list_provider_configs)
                .post(crate::handlers::configure_provider),
        );

    // Shared Shield policy-admin routes (one implementation, zero
    // per-service code).
    router
        .route(
            "/v1/admin/policy-sets",
            get(sentin8::shield::admin::list_policy_sets::<SimulatorState>),
        )
        .route(
            "/v1/admin/policy-sets/{name}",
            get(sentin8::shield::admin::get_policy_set::<SimulatorState>)
                .put(sentin8::shield::admin::put_policy_set::<SimulatorState>)
                .delete(sentin8::shield::admin::delete_policy_set::<SimulatorState>),
        )
        .route(
            "/v1/admin/policy-sets/{name}/test",
            post(sentin8::shield::admin::test_policy_set::<SimulatorState>),
        )
}
