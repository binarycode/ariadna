# Project Structure Capability

## Purpose

Defines the workspace organization and crate layout for the Ariadna ESP32-S3 firmware project.

## Requirements

### Requirement: Cargo workspace configuration

The repository SHALL have a root `Cargo.toml` that defines a Cargo workspace with member crates.

#### Scenario: Workspace includes firmware crate

- **WHEN** running `cargo metadata` from repository root
- **THEN** the workspace members list includes "firmware"

#### Scenario: Workspace includes gnss-emulator crate

- **WHEN** running `cargo metadata` from repository root
- **THEN** the workspace members list includes "gnss-emulator"

### Requirement: Firmware crate exists as workspace member

The workspace SHALL contain a `firmware/` directory with its own `Cargo.toml` configured as an ESP-IDF application.

#### Scenario: Firmware crate is valid

- **WHEN** examining `firmware/Cargo.toml`
- **THEN** it defines a binary crate with esp-idf-svc as a target-conditional dependency

### Requirement: GNSS emulator crate exists as workspace member

The workspace SHALL contain a `gnss-emulator/` directory with its own `Cargo.toml` configured as a WebAssembly library.

#### Scenario: GNSS emulator crate is valid

- **WHEN** examining `gnss-emulator/Cargo.toml`
- **THEN** it defines a library crate targeting WebAssembly
