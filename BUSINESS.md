# Simul8:Control - Business Requirements & Functionality

> Audience: product owners, business analysts, and anyone evaluating what
> Simul8:Control **does for the business**. For architecture read `README.md`;
> for wire-level detail read `DESIGN.md`.

## 1. Business Purpose

- Give an operator one place to see and drive every simulator in an
  environment.
- Let an environment opt into a simulator the same way it configures the real
  provider - explicitly, per environment, audited.
- Make simulated time and synthetic data controllable so a deferred event
  fires without waiting.

## 2. Business Scope (What the Service Provides)

| Capability | What it does |
|---|---|
| Simulator registry | Lists every simulator family member and its enabled state |
| Scenario registry | Registers a named deterministic script per simulator and activates one |
| Per-environment opt-in | Records the provider configuration an environment entered and the enable switch |
| Simulated clock | Advances simulated time for one environment |
| Seeded world | Stores synthetic entities per environment |
| Message log | Lists every recorded simulated interaction |
| Reset | Returns an environment to its seeded state |

### What the service does NOT own

| Concern | Owner |
|---|---|
| Protocol endpoints (the outside party's wire shape) | Each family service |
| The environment's business records | The counterparty service |
| Identity and credentials | Sentin8:Auth |
| Authorization decisions | Shield |

## 3. Business Capabilities

| Area | Business rule |
|---|---|
| Determinism | A scenario that would read the wall clock or randomness is refused at registration |
| Explicit opt-in | An environment with no provider configuration does not use the simulator |
| Enablement | A disabled simulator refuses rather than pretending |
| Audit | Every operator mutation is audited |

## 4. Business Events (Outbound)

| Event | When it fires |
|---|---|
| `simul8:control:scenario:activated` | A scenario is activated |
| `simul8:control:clock:advanced` | Simulated time moves forward |
| `simul8:control:provider:configured` | An environment opts in (or out) for a family |
| `simul8:control:environment:reset` | The environment is reset |
| `simul8:control:simulator:enabled` | A simulator is enabled or disabled |

## 5. Business Rules & Invariants

1. A scenario is deterministic.
2. Nothing defaults to a simulator: an environment opts in through its provider
   configuration.
3. `env_id` scopes every record.
4. Every mutation is journaled.

## 6. Target-User Roles & Use Cases

| Persona | What they do with the control plane |
|---|---|
| Operator | Enables a simulator, picks a scenario, advances the clock, resets an environment |
| Developer | Registers a scenario and seeds the synthetic world in a test environment |
| QA | Reads the message log to confirm an interaction happened |

## 7. KPIs / Success Criteria

| KPI | Target |
|---|---|
| Opt-in clarity | An operator can state whether an environment uses a simulator and why |
| Determinism | The same scenario always produces the same bytes |
| Auditability | Every operator action leaves a journal row |

## 8. Dependencies & Reliance on Other Services

| Dependency | For what |
|---|---|
| Sentin8:Auth | Machine credentials, token verification |
| Shield | Every authorization decision |
| Sentin8:Bus | Outbox events; MemBus state to family services |
| Sentin8:Sys | Audit journal ingest |
| Sentin8:Dash | SDUI admin pages |

## 9. Acceptance Criteria

1. An operator can enable a simulator, activate a scenario, advance the clock,
   and reset an environment through the console.
2. An environment with no provider configuration does not reach the simulator.
3. Every operator action is authorized by Shield and journaled.
4. The schema applies cleanly to a live database with RLS enabled and forced on
   every tenant table.

## 10. Open Business Questions

- Whether a scenario activation should expire after a TTL.
