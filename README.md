# Simul8:Control

**Website: [simul8.sentin8.dev](https://simul8.sentin8.dev/)** - the product pages, the per-service design of record, and the security model.

The simulator control plane: the simulator registry, the deterministic
scenario registry, the simulated clock, the seeded synthetic world, the
message log (run record), and per-environment opt-in state.

## 1. Summary

Simul8:Control is the one place an operator sees every simulator and the
state behind it. Each family service (mobile, mail, push, pki, identity,
cards, payments, data) owns its own protocol endpoints and answers the real
outside party's wire protocol; the control plane owns the cross-family
records and publishes scenario, clock, and opt-in state so family services
never call it on a request path.

## 2. Motivation

Simulators across the tree were test-only branches inside the services they
simulated. Lifting them out needs a place for the shared state: which
scenario is active, what time it is, what the synthetic world contains, and
which environments have opted into a simulator at all.

## 3. Architecture & High-Level Design

```mermaid
graph TD
    OP["Operator (console or Dash)"] -->|"BFF proxy"| CTRL["simul8:control"]
    CTRL -->|"MemBus scenario / clock / opt-in state"| FAM["simul8:{mobile,mail,push,pki,identity,cards,payments,data}"]
    FAM -->|"record run + audit"| PG[("database simul8 / schema control, per-family schemas")]
    CTRL --> PG
    CTRL -->|"outbox -> produce"| BUS["Sentin8:Bus"]
    CTRL -->|"audit -> POST /v1/audit"| SYS["Sentin8:Sys"]
```

## 4. Key Traits and Data Structures

- **The scenario.** A named deterministic script per simulator; activation
  records one active scenario and moves the cache forward.
- **The environment opt-in (`env_provider_configs`).** One row per
  `(env_id, family)` holding the provider configuration an operator entered
  and the enable switch. An environment with no row uses the real party.
- **The simulated clock.** One row per environment with an offset; a
  simulator that plays time reads it, never the wall clock.
- **The run record.** Every simulated interaction, readable through the
  message log.

## 5. Rationale, Trade-offs, and Alternatives

- **Why a separate control plane**: the shared state is cross-family, and a
  process per family duplicating it would drift.
- **Why the control plane is never on a request path**: family services cache
  scenario, clock, and opt-in state; a control-plane outage degrades the
  operator surface, not protocol traffic.
- **Rejected: putting the control plane inside each family**: the scenario and
  clock would need to agree across families, and the operator console would
  need N connections.

## 6. Internal Implementation & Invariants

- `env_id` is the sole tenant key; every tenant table carries forced RLS.
- Every mutation writes its outbox row and audit journal row in one tenant
  transaction.
- The scenario cache is refreshed on activation, never per request.

## 7. Unresolved Questions / Future Designs

- Whether scenario activation should carry a TTL so a forgotten scenario
  expires.

## Documentation map

`README.md` (this file), `DESIGN.md` (wire/table level), `BUSINESS.md`
(functionality). Design of record: `../design/sentin8-simul8-simulators-design.md`.
