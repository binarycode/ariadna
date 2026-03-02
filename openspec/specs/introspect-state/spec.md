# Introspect State Capability

## Status: REMOVED

This capability was removed during the rewrite. The `IntrospectState` event and `utils::introspect_state_service` no longer exist.

State inspection for testing is now achieved by subscribing to specific topics via `IEventBus.subscribe()` and observing published events.
