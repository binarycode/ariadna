# GNSS Tracking Capability

## Purpose

Provides GNSS position tracking via UART-connected GNSS module, parsing NMEA sentences and publishing position events to the event bus.

## Requirements

### Requirement: Gnss service spawns GNSS listener thread

The `IGnss` service SHALL provide a `run` method that spawns a thread to listen for GNSS data via UART and returns a `JoinHandle`.

#### Scenario: Successful execution

- **WHEN** `run()` is called
- **THEN** the service SHALL obtain a sender from `IEventBus`
- **THEN** the service SHALL spawn a thread that reads from `IGnssUart`
- **THEN** the service SHALL return `Ok(JoinHandle<()>)`

### Requirement: Gnss service parses NMEA GGA sentences

The Gnss service SHALL parse received UART data as NMEA sentences using the nmea crate, extracting position from GGA sentences.

#### Scenario: Valid GGA sentence with coordinates

- **WHEN** a valid NMEA GGA sentence with latitude and longitude is received
- **THEN** the service SHALL parse latitude and longitude from the sentence
- **THEN** the service SHALL publish a `GnssFix { latitude, longitude }` event via the event bus sender

#### Scenario: Valid GGA sentence without coordinates

- **WHEN** a valid NMEA GGA sentence is received but latitude or longitude is missing
- **THEN** the service SHALL log a warning
- **THEN** the service SHALL continue listening for more data

#### Scenario: Non-GGA NMEA sentence received

- **WHEN** a valid NMEA sentence other than GGA is received
- **THEN** the service SHALL ignore it
- **THEN** the service SHALL continue listening for more data

#### Scenario: Invalid NMEA data received

- **WHEN** malformed or unparseable data is received from UART
- **THEN** the service SHALL log a warning
- **THEN** the service SHALL continue listening for more data

### Requirement: Gnss service handles UART errors

The Gnss service SHALL terminate the listener thread when UART read returns an error.

#### Scenario: UART read error

- **WHEN** `IGnssUart.read()` returns an error
- **THEN** the service SHALL log the error
- **THEN** the listener thread SHALL exit

### Requirement: Gnss service handles channel send failures

The Gnss service SHALL terminate when the event channel is closed.

#### Scenario: Channel closed

- **WHEN** sending a GnssFix event to the channel fails
- **THEN** the service SHALL log the error
- **THEN** the listener thread SHALL exit

### Requirement: Gnss service is injectable via Shaku

The Gnss service SHALL implement `shaku::Interface` as `IGnss` and be injectable with `IEventBus`, `IGnssUart`, and `ILog` dependencies.

#### Scenario: Service dependency injection

- **WHEN** the module is built with Gnss
- **THEN** `IGnss` SHALL be resolvable
- **THEN** the service SHALL have `IEventBus`, `IGnssUart`, and `ILog` injected

### Requirement: Application initializes Gnss service

The Application SHALL call `IGnss.run()` after `IEventBus.init()` to start GNSS monitoring.

#### Scenario: GNSS monitoring initialization

- **WHEN** `Application.run()` is called
- **THEN** the application SHALL call `IGnss.run()` before starting `IEventBus.run()`
