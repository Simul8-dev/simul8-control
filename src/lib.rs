// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Simul8:Control
// SPDX-License-Identifier: Apache-2.0

//! # Simul8:Control - the simulator control plane
//!
//! The control plane owns the cross-family records: the simulator registry,
//! the scenario registry, the simulated clock, the seeded world, the run log
//! (the message log), and the reset operation. It publishes scenario and
//! clock state so family services can cache it and stay off the control-plane
//! request path.
//!
//! Boot runs on the platform `sentin8-shell` crate: the registration flag,
//! the PQ provider, config, the capped pool, the state binding, the OpenAPI
//! merge, the middleware stack and the PQ-TLS listener are shell-owned, as
//! are the outbox relay and the audit-journal pusher.
//!
//! Design reference: `simul8/DESIGN.md` section 4 and
//! `design/sentin8-simul8-simulators-design.md` section 4.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

/// The family's HTTP handlers.
pub mod handlers;
/// OpenAPI spec assembly.
pub mod openapi;
/// Service self-registration declarations.
pub mod registration;
/// Axum state construction and the router.
pub mod server;


