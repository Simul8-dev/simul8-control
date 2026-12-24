# Simul8:Control - the control plane

The one place an operator sees every simulator and the state behind it: the
scenario registry, the simulated clock, the seeded synthetic world, the message
log, and the per-environment opt-in.

## What it owns

- The simulator registry and each simulator's enable state per environment
- The deterministic scenario registry and scenario activation
- The simulated clock: read time and advance it for one environment
- The seeded world: synthetic phone numbers, devices, cards, accounts,
  identities, watchlists, positions
- The message log (run record) and the environment reset
- The per-environment provider configuration (`env_provider_configs`), which is
  published over MemBus so the family services never read another service's
  tables

## What it never does

- It never sits on a protocol request path. Scenario and clock state reach the
  family services over MemBus and are cached there, so a family service keeps
  answering its outside party's protocol when the control plane is unreachable.
- It never answers a simulated interaction itself: each family service owns its
  own protocol endpoints.

## Full documentation

The complete detail lives in this product's sub-pages:

- [Architecture (DDD)](design) - harvested from the service's repository at
  build time.
- [Business rules (BRD)](business) - harvested from the service's repository at
  build time.
- [Security](security) - harvested from the service's repository at build time.
- [Overview (repo README)](/docs/reference/control/) - the maintainer's README
  in the consolidated reference section.
