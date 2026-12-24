# Simul8:Control - Detailed Design Document

> Wire-level and table-level design of the simulator control plane. For the
> overview read `README.md`; for the business functionality read `BUSINESS.md`.
> Design of record: `../../design/sentin8-simul8-simulators-design.md`.

## 1. Scope & Context

**Owns**: the simulator registry, the scenario registry, the per-environment
opt-in (`env_provider_configs`), the simulated clock, the seeded world, the
message log, the reset operation, and the shared management surface every
family service inherits from `simul8-runtime`.

**Does NOT own**: protocol endpoints (each family service owns its own), the
outside party's identity (the environment's provider configuration supplies
it), a tenant's business records (the counterparty service owns those), or
any live traffic.

```mermaid
graph TD
    subgraph CONTROL["simul8:control (schema control)"]
        API["management API<br/>/v1/clock /v1/scenarios /v1/seeds /v1/simulators /v1/provider-configs"]
        RUN["simul8-runtime<br/>/v1/health /v1/simulators /v1/runs /v1/reset /v1/admin/*"]
        OB["outbox relay"]
        AUD["audit journal pusher"]
    end
    PG[("database simul8 / schema control")]
    FAM["family services (cache scenario / clock / opt-in)"]
    CON["operator console + Dash"]

    CON -->|"BFF proxy"| API
    CON --> RUN
    API --> PG
    RUN --> PG
    API -->|"MemBus state"| FAM
    API --> OB --> BUS["Sentin8:Bus"]
    PG --> AUD --> SYS["Sentin8:Sys"]
```

## 2. Runtime Architecture

The service boots on `sentin8-shell` (registration flag, PQ provider, capped
pool, TLS listener, outbox relay, audit pusher). `build_state` builds the
`SimulatorState` from `simul8-runtime` with the control family config
(`SIMULATORS = ["scenario", "clock", "seed", "log"]`).

## 3. Data Model

Schema `control` in database `simul8`, role `simul8_control_service`
(`bypass_rls: false`). Every tenant table carries `env_id` and forced RLS.

```mermaid
erDiagram
    SIMULATORS {
        uuid id PK
        uuid env_id
        text family
        text simulator
        bool enabled
        text active_scenario
    }
    SCENARIOS {
        uuid id PK
        uuid env_id
        text family
        text simulator
        text name
        jsonb script
        bool active
    }
    ENV_PROVIDER_CONFIGS {
        uuid id PK
        uuid env_id
        text family
        text provider_kind
        jsonb provider_config
        bool enabled
    }
    CLOCK {
        uuid env_id PK
        timestamptz simulated_now
        bigint offset_seconds
    }
    SEEDS {
        uuid id PK
        uuid env_id
        text kind
        jsonb row
    }
    RUNS {
        uuid id PK
        uuid env_id
        text simulator
        jsonb request
        jsonb response
        text outcome
    }
    SIMULATORS ||--o{ RUNS : "records"
    ENV_PROVIDER_CONFIGS ||--o{ SIMULATORS : "opts in"
```

## 4. API Surface

| Method | Path | Gate | Event |
|---|---|---|---|
| GET | `/v1/health` | none | - |
| GET | `/v1/clock` | `simul8:control:simulator:read` | - |
| POST | `/v1/clock/advance` | `simul8:control:simulator:write` | `simul8:control:clock:advanced` |
| GET/POST | `/v1/scenarios` | read / write | - / `simul8:control:scenario:created` |
| GET/POST | `/v1/seeds` | read / write | - |
| GET/POST | `/v1/simulators`, `/v1/simulators/{simulator}/enable\|disable` | read / write | `simul8:control:simulator:enabled` |
| GET/POST | `/v1/provider-configs` | read / write | `simul8:control:provider:configured` |
| POST | `/v1/scenarios/{id}/activate` | write | `simul8:control:scenario:activated` |
| GET | `/v1/runs` | read | - |
| POST | `/v1/reset` | write | `simul8:control:environment:reset` |
| GET | `/v1/admin/ui/{page}`, `/v1/admin/{resource}` | read | - |

The opt-in (`POST /v1/provider-configs`) records an environment's provider
configuration for one family and publishes `simul8:control:provider:configured`
so the family service refreshes its cache. A scenario is refused at
`POST /v1/scenarios` and `activate` if it is not deterministic
(`simul8_contracts::validate_deterministic`).

## 5. Cross-Cutting Concerns

- **AuthN/AuthZ**: certificate first, bearer second; Shield decides every action.
- **Tenant + RLS**: `sentin8_set_tenant_context` awaited on the same connection;
  explicit `env_id` predicate on every query.
- **Audit**: every mutation writes `audit_journal` in the same transaction.
- **Events**: outbox-first on stream family `simul8`.

## 6. Failure Modes & Recovery

| Failure | Behaviour |
|---|---|
| Control plane unreachable | family services keep their cached scenario / clock / opt-in |
| Unknown family on a management call | 422 naming the family |
| Non-deterministic scenario | 422 with the offending key path |
| Database outage | management calls fail closed with 503 |

## 7. Concurrency & Performance Model

Capped pool owned by the shell (`max_connections` capped); one transaction per
mutation; the scenario / opt-in caches are `RwLock<HashMap<...>>` read per
request and written on activation / provider-config change.

## 8. Invariants, Insecure-Defaults Rejected, Unsafe Rationale

- A scenario is validated deterministic before activation.
- An environment with no `env_provider_configs` row is not opted in.
- Every tenant table has RLS enabled and forced (verified against a live
  schema).
- No `unsafe` code.

## 9. Testing Strategy

- Unit: the contracts' determinism check, the family enum round-trip.
- Integration: each management endpoint through the real wire path, schema
  applied to a live database.
- E2E: the operator surface through the browser and the BFF proxy.

```mermaid
graph TD
    U["Unit: simul8-sdk contracts"] --> I["Integration: control endpoints + live schema"]
    I --> E["E2E: console + Dash"]
```

## 10. Open Questions

- Whether scenario activation expires after a TTL.
