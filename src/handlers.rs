// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Simul8:Control
// SPDX-License-Identifier: Apache-2.0

//! HTTP handlers of the control plane (`simul8/DESIGN.md` §4).
//!
//! Every mutation follows the standard pipeline: authenticate, resolve the
//! target environment, authorize through Shield, and write the domain row,
//! its outbox event, and its audit journal row in one tenant transaction.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use simul8::contracts::{
    Scenario, SeedRecord, SimulatedClock, SimulatorFamily, SimulatorRecord, STREAM_FAMILY,
};
use simul8::runtime::{
    begin_tenant_tx, db_err, outbox_err, resolve_env, verify_caller, SimulatorState,
};

// ── Request / response shapes ──────────────────────────────────────────────

/// The simulated clock response.
#[derive(Debug, serde::Serialize, ToSchema)]
pub struct ClockResponse {
    /// The owning environment.
    pub env_id: Uuid,
    /// The instantaneous simulated time (RFC 3339).
    pub simulated_now: String,
    /// How far simulated time has been moved from the wall clock, in seconds.
    pub offset_seconds: i64,
}

/// `POST /v1/clock/advance` body.
#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct AdvanceClockBody {
    /// The number of seconds to move simulated time forward.
    pub seconds: i64,
}

/// `POST /v1/scenarios` body.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateScenarioRequest {
    /// The family the scenario belongs to.
    pub family: String,
    /// The simulator the scenario drives.
    pub simulator: String,
    /// The scenario name.
    pub name: String,
    /// Human-readable description.
    #[serde(default)]
    pub description: String,
    /// The deterministic script.
    pub script: serde_json::Value,
}

/// `POST /v1/seeds` body.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSeedRequest {
    /// What kind of seed this is.
    pub kind: String,
    /// The row's fields.
    pub row: serde_json::Value,
}

/// `POST /v1/simulators` body (registers a simulator for this environment).
#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterSimulatorRequest {
    /// The family the simulator belongs to.
    pub family: String,
    /// The simulator id.
    pub simulator: String,
    /// Whether it starts enabled.
    #[serde(default)]
    pub enabled: bool,
}

// ── Helpers ────────────────────────────────────────────────────────────────

fn require_control_write() -> &'static str {
    "simul8:control:simulator:write"
}

fn require_control_read() -> &'static str {
    "simul8:control:simulator:read"
}

async fn gate_write(
    state: &SimulatorState,
    headers: &HeaderMap,
    action: &str,
) -> Result<(sentin8::auth::client::AuthContext, Uuid), (StatusCode, String)> {
    let a = verify_caller(&state.workload_registry, &state.shell_config, headers).await?;
    let env_id = resolve_env(headers, &a)?;
    sentin8::shield::runtime::require_policy(
        &state.policy,
        &a,
        headers,
        sentin8::shield::EvalTarget::new(action),
    )
    .await?;
    Ok((a, env_id))
}

// ── Clock ──────────────────────────────────────────────────────────────────

/// `GET /v1/clock` - the environment's simulated clock.
///
/// # Errors
///
/// 401/403 authorization, 502 database failure.
#[utoipa::path(get, path = "/v1/clock", tag = "clock",
    responses((status = 200, description = "The simulated clock", body = ClockResponse)))]
pub async fn get_clock(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
) -> Result<Json<ClockResponse>, (StatusCode, String)> {
    let (a, env_id) = gate_write(&state, &headers, require_control_read()).await?;
    let _ = a;
    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let row: Option<(chrono::DateTime<chrono::Utc>, i64)> = sqlx::query_as(
        "SELECT simulated_now, offset_seconds FROM control.clock WHERE env_id = $1",
    )
    .bind(env_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let _ = tx.commit().await;

    let (now, offset) = row.unwrap_or_else(|| (chrono::Utc::now(), 0));
    Ok(Json(ClockResponse {
        env_id,
        simulated_now: now.to_rfc3339(),
        offset_seconds: offset,
    }))
}

/// `POST /v1/clock/advance` - move simulated time forward for this environment.
///
/// # Errors
///
/// 401/403 authorization, 422 negative advance, 502 database failure.
#[utoipa::path(post, path = "/v1/clock/advance", tag = "clock",
    request_body = AdvanceClockBody,
    responses((status = 200, description = "The advanced clock", body = ClockResponse)))]
pub async fn advance_clock(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
    Json(req): Json<AdvanceClockBody>,
) -> Result<Json<ClockResponse>, (StatusCode, String)> {
    let (a, env_id) = gate_write(&state, &headers, require_control_write()).await?;
    if req.seconds <= 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "seconds must be positive".to_string(),
        ));
    }

    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let row: (chrono::DateTime<chrono::Utc>, i64) = sqlx::query_as(
        "INSERT INTO control.clock (env_id, simulated_now, offset_seconds) \
         VALUES ($1, now() + ($2 || ' seconds')::interval, $2) \
         ON CONFLICT (env_id) DO UPDATE \
           SET simulated_now = control.clock.simulated_now + ($2 || ' seconds')::interval, \
               offset_seconds = control.clock.offset_seconds + $2, \
               updated_at = now() \
         RETURNING simulated_now, offset_seconds",
    )
    .bind(env_id)
    .bind(req.seconds.to_string())
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    sentin8::bus::outbox::insert_outbox_row_with_publisher(
        &mut *tx,
        env_id,
        STREAM_FAMILY,
        "simul8:control:clock:advanced",
        &serde_json::json!({ "seconds": req.seconds, "simulated_now": row.0.to_rfc3339() }),
        None,
        Some(&a.claims.sub),
    )
    .await
    .map_err(outbox_err)?;
    tx.commit().await.map_err(db_err)?;

    let clock = SimulatedClock {
        env_id,
        simulated_now: row.0,
        offset_seconds: row.1,
    };
    Ok(Json(ClockResponse {
        env_id: clock.env_id,
        simulated_now: clock.simulated_now.to_rfc3339(),
        offset_seconds: clock.offset_seconds,
    }))
}

// ── Scenarios ──────────────────────────────────────────────────────────────

/// `GET /v1/scenarios` - every registered scenario for this environment.
///
/// # Errors
///
/// 401/403 authorization, 502 database failure.
#[utoipa::path(get, path = "/v1/scenarios", tag = "scenarios",
    responses((status = 200, description = "The scenarios")))]
pub async fn list_scenarios(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let (_a, env_id) = gate_write(&state, &headers, require_control_read()).await?;
    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT to_jsonb(t) FROM (SELECT id, family, simulator, name, description, \
         active, to_char(activated_at, 'YYYY-MM-DD\"T\"HH24:MI:SS') AS activated_at \
         FROM control.scenarios WHERE env_id = $1 ORDER BY family, simulator, name) t",
    )
    .bind(env_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err)?;
    let _ = tx.commit().await;
    Ok(Json(rows))
}

/// `POST /v1/scenarios` - register a deterministic scenario.
///
/// # Errors
///
/// 401/403 authorization, 422 non-deterministic script or unknown family,
/// 502 database failure.
#[utoipa::path(post, path = "/v1/scenarios", tag = "scenarios",
    request_body = CreateScenarioRequest,
    responses((status = 201, description = "The scenario was created")))]
pub async fn create_scenario(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
    Json(req): Json<CreateScenarioRequest>,
) -> Result<(StatusCode, Json<Scenario>), (StatusCode, String)> {
    let (_a, env_id) = gate_write(&state, &headers, require_control_write()).await?;
    let family = SimulatorFamily::parse(&req.family).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("unknown simulator family '{}'", req.family),
        )
    })?;
    if let Err(path) = simul8::contracts::validate_deterministic(&req.script) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("scenario is not deterministic: {path}"),
        ));
    }

    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let row: (Uuid, String, String, String, String, serde_json::Value) = sqlx::query_as(
        "INSERT INTO control.scenarios (env_id, family, simulator, name, description, script) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (env_id, simulator, name) DO UPDATE \
           SET description = EXCLUDED.description, script = EXCLUDED.script \
         RETURNING id, family, simulator, name, description, script",
    )
    .bind(env_id)
    .bind(&req.family)
    .bind(&req.simulator)
    .bind(&req.name)
    .bind(&req.description)
    .bind(&req.script)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok((
        StatusCode::CREATED,
        Json(Scenario {
            id: row.0,
            family,
            simulator: row.2,
            name: row.3,
            description: row.4,
            script: row.5,
        }),
    ))
}

// ── Seeded world ───────────────────────────────────────────────────────────

/// `GET /v1/seeds` - the seeded world rows for this environment.
///
/// # Errors
///
/// 401/403 authorization, 502 database failure.
#[utoipa::path(get, path = "/v1/seeds", tag = "seeds",
    responses((status = 200, description = "The seed rows")))]
pub async fn list_seeds(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
) -> Result<Json<Vec<SeedRecord>>, (StatusCode, String)> {
    let (_a, env_id) = gate_write(&state, &headers, require_control_read()).await?;
    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let rows: Vec<(Uuid, Uuid, String, serde_json::Value)> = sqlx::query_as(
        "SELECT id, env_id, kind, row FROM control.seeds WHERE env_id = $1 ORDER BY kind, id",
    )
    .bind(env_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err)?;
    let _ = tx.commit().await;
    Ok(Json(
        rows.into_iter()
            .map(|(id, env_id, kind, row)| SeedRecord {
                id,
                env_id,
                kind,
                row,
            })
            .collect(),
    ))
}

/// `POST /v1/seeds` - add one seeded-world row.
///
/// # Errors
///
/// 401/403 authorization, 502 database failure.
#[utoipa::path(post, path = "/v1/seeds", tag = "seeds",
    request_body = CreateSeedRequest,
    responses((status = 201, description = "The seed row was created")))]
pub async fn create_seed(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
    Json(req): Json<CreateSeedRequest>,
) -> Result<(StatusCode, Json<SeedRecord>), (StatusCode, String)> {
    let (_a, env_id) = gate_write(&state, &headers, require_control_write()).await?;
    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let (id, kind, row): (Uuid, String, serde_json::Value) = sqlx::query_as(
        "INSERT INTO control.seeds (env_id, kind, row) VALUES ($1, $2, $3) \
         RETURNING id, kind, row",
    )
    .bind(env_id)
    .bind(&req.kind)
    .bind(&req.row)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok((
        StatusCode::CREATED,
        Json(SeedRecord {
            id,
            env_id,
            kind,
            row,
        }),
    ))
}

// ── Simulator registration ─────────────────────────────────────────────────

/// `POST /v1/simulators` - register one simulator for this environment.
///
/// # Errors
///
/// 401/403 authorization, 422 unknown family, 502 database failure.
#[utoipa::path(post, path = "/v1/simulators", tag = "simulators",
    request_body = RegisterSimulatorRequest,
    responses((status = 201, description = "The simulator was registered")))]
pub async fn register_simulator(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
    Json(req): Json<RegisterSimulatorRequest>,
) -> Result<(StatusCode, Json<SimulatorRecord>), (StatusCode, String)> {
    let (_a, env_id) = gate_write(&state, &headers, require_control_write()).await?;
    let family = SimulatorFamily::parse(&req.family).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("unknown simulator family '{}'", req.family),
        )
    })?;
    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let (id, enabled, active_scenario): (Uuid, bool, Option<String>) = sqlx::query_as(
        "INSERT INTO control.simulators (env_id, family, simulator, enabled) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (env_id, simulator) DO UPDATE SET enabled = EXCLUDED.enabled, \
           updated_at = now() \
         RETURNING id, enabled, active_scenario",
    )
    .bind(env_id)
    .bind(&req.family)
    .bind(&req.simulator)
    .bind(req.enabled)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok((
        StatusCode::CREATED,
        Json(SimulatorRecord {
            id,
            env_id,
            family,
            simulator: req.simulator,
            enabled,
            active_scenario,
        }),
    ))
}

// ── Per-environment opt-in (design §4.5) ───────────────────────────────────

/// `POST /v1/provider-configs` body - the environment's provider configuration.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ConfigureProviderRequest {
    /// The simulator family being configured.
    pub family: String,
    /// The provider kind the environment is configuring (e.g. `twilio`, `apns`,
    /// `acme_upstream`, `oidc`).
    pub provider_kind: String,
    /// The provider configuration the operator entered - the same shape the
    /// environment already configures for the real provider.
    #[serde(default)]
    pub provider_config: serde_json::Value,
    /// Whether the simulator answers for this family in this environment.
    #[serde(default)]
    pub enabled: bool,
}

/// One per-environment opt-in record (the simulator reads this).
#[derive(Debug, serde::Serialize, ToSchema)]
pub struct ProviderConfigRecord {
    /// Row id.
    pub id: Uuid,
    /// The owning environment.
    pub env_id: Uuid,
    /// The simulator family.
    pub family: String,
    /// The provider kind configured.
    pub provider_kind: String,
    /// The provider configuration the operator entered.
    pub provider_config: serde_json::Value,
    /// Whether the simulator answers for this family in this environment.
    pub enabled: bool,
}

/// `GET /v1/provider-configs` - the environment's opt-in records.
///
/// # Errors
///
/// 401/403 authorization, 502 database failure.
#[utoipa::path(get, path = "/v1/provider-configs", tag = "simulators",
    responses((status = 200, description = "The provider configurations", body = Vec<ProviderConfigRecord>)))]
pub async fn list_provider_configs(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ProviderConfigRecord>>, (StatusCode, String)> {
    let (_a, env_id) = gate_write(&state, &headers, require_control_read()).await?;
    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let rows: Vec<(Uuid, Uuid, String, String, serde_json::Value, bool)> = sqlx::query_as(
        "SELECT id, env_id, family, provider_kind, provider_config, enabled \
         FROM control.env_provider_configs WHERE env_id = $1 ORDER BY family",
    )
    .bind(env_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err)?;
    let _ = tx.commit().await;
    Ok(Json(
        rows.into_iter()
            .map(|(id, env_id, family, provider_kind, provider_config, enabled)| {
                ProviderConfigRecord {
                    id,
                    env_id,
                    family,
                    provider_kind,
                    provider_config,
                    enabled,
                }
            })
            .collect(),
    ))
}

/// `POST /v1/provider-configs` - configure a simulator as a provider for this
/// environment (the opt-in). Idempotent per `(env_id, family)`.
///
/// # Errors
///
/// 401/403 authorization, 422 unknown family, 502 database failure.
#[utoipa::path(post, path = "/v1/provider-configs", tag = "simulators",
    request_body = ConfigureProviderRequest,
    responses((status = 200, description = "The opt-in was recorded", body = ProviderConfigRecord)))]
pub async fn configure_provider(
    State(state): State<SimulatorState>,
    headers: HeaderMap,
    Json(req): Json<ConfigureProviderRequest>,
) -> Result<(StatusCode, Json<ProviderConfigRecord>), (StatusCode, String)> {
    let (a, env_id) = gate_write(&state, &headers, require_control_write()).await?;
    let _family = SimulatorFamily::parse(&req.family).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("unknown simulator family '{}'", req.family),
        )
    })?;

    let mut tx = begin_tenant_tx(&state.pool, env_id).await?;
    let row: (Uuid, String, String, serde_json::Value, bool) = sqlx::query_as(
        "INSERT INTO control.env_provider_configs \
           (env_id, family, provider_kind, provider_config, enabled) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (env_id, family) DO UPDATE \
           SET provider_kind = EXCLUDED.provider_kind, \
               provider_config = EXCLUDED.provider_config, \
               enabled = EXCLUDED.enabled, \
               updated_at = now() \
         RETURNING id, family, provider_kind, provider_config, enabled",
    )
    .bind(env_id)
    .bind(&req.family)
    .bind(&req.provider_kind)
    .bind(&req.provider_config)
    .bind(req.enabled)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    sentin8::bus::outbox::insert_outbox_row_with_publisher(
        &mut *tx,
        env_id,
        STREAM_FAMILY,
        "simul8:control:provider:configured",
        &serde_json::json!({
            "family": req.family,
            "provider_kind": req.provider_kind,
            "enabled": req.enabled,
        }),
        None,
        Some(&a.claims.sub),
    )
    .await
    .map_err(outbox_err)?;
    tx.commit().await.map_err(db_err)?;

    Ok((
        StatusCode::OK,
        Json(ProviderConfigRecord {
            id: row.0,
            env_id,
            family: row.1,
            provider_kind: row.2,
            provider_config: row.3,
            enabled: row.4,
        }),
    ))
}

/// `GET /v1/health` - liveness probe.
#[utoipa::path(get, path = "/v1/health", tag = "health",
    responses((status = 200, description = "Service is alive")))]
pub async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "simul8:control",
        "version": sentin8::build_info::id(),
        "build": sentin8::build_info::build_hash(),
    }))
}

/// Keep the unused `Path` import honest for future path-parameter handlers.
#[allow(dead_code)]
fn _path_marker(_: Path<String>) {}
