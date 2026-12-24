// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Simul8:Control
// SPDX-License-Identifier: Apache-2.0

//! Simul8:Control - the simulator control plane.
//!
//! Owns the simulator registry, the scenario registry, the simulated clock,
//! the seeded world, the run log and the reset operation. Design: DESIGN.md.

use utoipa::OpenApi;

mod handlers;
mod openapi;
mod registration;
mod server;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    sentin8::shell::serve(
        sentin8::shell::Sentin8Shell::new("simul8:control", "SIMUL8_CONTROL")
            .with_registration(registration::print)
            .with_state(server::build_state)
            .with_own_health()
            .with_router(|router, _state| server::routes(router))
            .with_openapi(openapi::ControlOpenApi::openapi()),
    )
    .await
}
