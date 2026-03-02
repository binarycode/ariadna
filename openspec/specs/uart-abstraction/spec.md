# UART Abstraction Capability

## Purpose

Provides platform-abstracted UART access for GNSS module communication, with hardware implementation on ESP32 and no-op stub for local testing.

## Requirements

### Requirement: GnssUart provides line-based UART reading

The `IGnssUart` service SHALL provide a `read` method that reads a line from the UART, returning `Result<String>`.

#### Scenario: Reading on xtensa target

- **WHEN** `read()` is called on xtensa architecture with initialized UART
- **THEN** the service SHALL read a line from the UART hardware
- **THEN** the service SHALL return `Ok(String)`

#### Scenario: Reading on non-xtensa target

- **WHEN** `read()` is called on non-xtensa architecture
- **THEN** the service SHALL return an error

### Requirement: GnssUart configuration via build_parameters

The GnssUart on xtensa SHALL be configured at module build time via `build_parameters`.

#### Scenario: UART hardware initialization

- **WHEN** `RealGnssUart::build_parameters(uart, tx_pin, rx_pin)` is called
- **THEN** the service SHALL configure UART1 with 9600 baud rate
- **THEN** the service SHALL use GPIO43 for TX and GPIO44 for RX
- **THEN** the service SHALL create a `BufReader` wrapping the UART driver
- **THEN** the returned parameters SHALL be usable with shaku module builder

### Requirement: GnssUart uses platform-conditional compilation

The GnssUart SHALL use conditional compilation to provide different implementations per platform.

#### Scenario: Xtensa target compilation

- **WHEN** compiling for xtensa architecture
- **THEN** the `real_gnss_uart.rs` implementation SHALL be used
- **AND** the implementation SHALL use esp_idf_hal for UART access

#### Scenario: Non-xtensa target compilation

- **WHEN** compiling for non-xtensa architecture
- **THEN** the `null_gnss_uart.rs` implementation SHALL be used
- **AND** `read()` SHALL always return an error

### Requirement: GnssUart is injectable via Shaku

The GnssUart SHALL implement `shaku::Interface` as `IGnssUart` and be injectable.

#### Scenario: Service injection

- **WHEN** the module is built
- **THEN** `IGnssUart` SHALL be resolvable

### Requirement: GnssUart is mockable for testing

The GnssUart SHALL provide a mock implementation using mockall.

#### Scenario: Mock usage in tests

- **WHEN** a mock GnssUart is configured in tests
- **THEN** `read()` behavior SHALL be configurable via mockall expectations
- **THEN** tests can sequence responses to simulate UART data flow
