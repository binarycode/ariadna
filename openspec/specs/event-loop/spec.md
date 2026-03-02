# Event Loop Capability

## Purpose

Manages the core event processing loop for the ESP32-S3 firmware via a publish-subscribe event bus, handling event dispatch and service lifecycle.

## Requirements

### Requirement: EventBus processes events from internal channel

The `IEventBus` service SHALL maintain an internal channel, initialized via `init()`, and process events via `run()`.

#### Scenario: EventBus must be initialized before use

- **WHEN** `run()` or `sender()` is called without prior `init()`
- **THEN** the method SHALL return an error with message "Event Bus is not initialized"

#### Scenario: EventBus processes events until Halt

- **WHEN** `run()` is called after `init()`
- **THEN** the service SHALL block processing events until a `Halt` event is received
- **AND** return `Ok(())` after the loop exits

### Requirement: Halt event terminates the loop

The EventBus SHALL broadcast a `Halt` event to all subscribers and terminate when `Halt` is received.

#### Scenario: Receiving Halt event

- **WHEN** an `Event::Halt` is sent through the channel
- **THEN** the `Halt` event SHALL be forwarded to all subscribers
- **THEN** `run()` SHALL return `Ok(())`

### Requirement: EventBus supports topic-based subscriptions

The EventBus SHALL allow services to subscribe to specific topics via `subscribe(topics)`, receiving only matching events plus `Halt`.

#### Scenario: Subscribing to a topic

- **WHEN** `subscribe(topics)` is called with a set of topics
- **THEN** the service SHALL return a `Receiver<Arc<Event>>`
- **AND** the receiver SHALL only receive events matching the subscribed topics
- **AND** the receiver SHALL always receive `Halt` events regardless of subscribed topics

#### Scenario: Subscribing with no topics

- **WHEN** `subscribe(BTreeSet::new())` is called
- **THEN** the receiver SHALL only receive `Halt` events

### Requirement: EventBus exposes a sender

The EventBus SHALL expose a `sender()` method returning a `Sender<Arc<Event>>` for publishing events.

#### Scenario: Sending an event

- **WHEN** `sender()` is called after `init()`
- **THEN** it SHALL return `Ok(Sender<Arc<Event>>)`
- **AND** events sent via that sender SHALL be processed by `run()`

### Requirement: Event enum defines all event variants

The `Event` enum SHALL define all event types used by the system.

#### Scenario: Event variants

- **WHEN** constructing events
- **THEN** the following variants SHALL be available:
  - `Event::GnssFix { latitude: f64, longitude: f64 }` - GNSS position fix
  - `Event::Halt` - signals system shutdown
  - `Event::Subscribe { topics: BTreeSet<Topic>, sender: Sender<Arc<Event>> }` - internal subscription registration

### Requirement: Topic enum for typed subscriptions

The `Topic` enum SHALL enumerate all subscribable event topics.

#### Scenario: Topic variants

- **WHEN** using topics
- **THEN** the following variants SHALL be available:
  - `Topic::GnssFix` - matches `Event::GnssFix` events

### Requirement: EventBus is injectable via Shaku

The EventBus SHALL implement `shaku::Interface` as `IEventBus` and be resolvable from `Module`.

#### Scenario: Resolving service from module

- **WHEN** `Module::builder().build()` is called
- **THEN** `IEventBus` SHALL be resolvable via `HasComponent::resolve`
