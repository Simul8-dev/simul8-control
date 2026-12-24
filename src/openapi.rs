// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Simul8:Control
// SPDX-License-Identifier: Apache-2.0

//! OpenAPI spec for Simul8:Control.

use utoipa::OpenApi;

use crate::handlers;

/// OpenAPI spec for the control plane.
#[derive(OpenApi)]
#[openapi(
    info(title = "Simul8:Control", version = "1.0.0"),
    paths(
        handlers::health,
        handlers::get_clock,
        handlers::advance_clock,
        handlers::list_scenarios,
        handlers::create_scenario,
        handlers::list_seeds,
        handlers::create_seed,
        handlers::register_simulator,
        handlers::list_provider_configs,
        handlers::configure_provider,
    ),
    components(schemas(
        handlers::ClockResponse,
        handlers::CreateScenarioRequest,
        handlers::CreateSeedRequest,
        handlers::RegisterSimulatorRequest,
        handlers::ConfigureProviderRequest,
        handlers::ProviderConfigRecord,
    )),
    tags(
        (name = "clock", description = "The simulated clock"),
        (name = "scenarios", description = "Deterministic scenario registry"),
        (name = "seeds", description = "The seeded world"),
        (name = "simulators", description = "The simulator registry"),
        (name = "health", description = "Liveness"),
    )
)]
pub struct ControlOpenApi;

/// Serialize the OpenAPI document for the registration dump.
pub fn dump() -> serde_json::Value {
    use utoipa::OpenApi as _;
    serde_json::to_value(ControlOpenApi::openapi()).unwrap_or(serde_json::Value::Null)
}
