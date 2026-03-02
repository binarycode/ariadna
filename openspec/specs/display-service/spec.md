# Display Service Capability

## Purpose

Provides display output for the status screen, with hardware implementation on ESP32 using an ILI9341 display and a no-op stub for local testing.

## Requirements

### Requirement: Display service follows DI architecture

The display service SHALL implement `shaku::Interface` as `IDisplay` and be injectable via shaku.

#### Scenario: Service is injectable via shaku

- **WHEN** a component requires display functionality
- **THEN** it SHALL receive the display service via shaku dependency injection

### Requirement: Display service clears screen

The display service SHALL provide a `clear(color: Color)` method to fill the entire screen with a solid color.

#### Scenario: Clear screen with color

- **WHEN** caller invokes `clear(color)`
- **THEN** the entire display SHALL be filled with the specified color
- **AND** the method SHALL return `Result<()>`

### Requirement: Display service renders text

The display service SHALL provide a `draw_text(text: &str, x: i32, y: i32, fg: Color, bg: Option<Color>)` method to render text at a given position.

#### Scenario: Render text string

- **WHEN** caller invokes `draw_text(text, x, y, fg, bg)`
- **THEN** the text SHALL be rendered at position (x, y) with the given foreground color
- **AND** the method SHALL return `Result<()>`

### Requirement: Color enum defines supported colors

The `Color` enum SHALL define the colors available for display operations.

#### Scenario: Color variants

- **WHEN** using colors
- **THEN** the following variants SHALL be available: `Black`, `White`, `Red`, `Green`, `Blue`

### Requirement: Platform-specific implementations

The display service SHALL provide different implementations based on target architecture.

#### Scenario: Real implementation on xtensa

- **WHEN** compiled for `target_arch = "xtensa"`
- **THEN** the service SHALL use `mipidsi` crate with ILI9341 driver over SPI

#### Scenario: No-op implementation on other platforms

- **WHEN** compiled for non-xtensa targets
- **THEN** the service SHALL use a no-op implementation that performs no hardware operations

### Requirement: Display service is mockable for testing

The display service SHALL provide a mock implementation using `mockall` for unit testing.

#### Scenario: Mock in unit tests

- **WHEN** running unit tests
- **THEN** the mock service SHALL be available via conditional compilation (`#[cfg(test)]`)
