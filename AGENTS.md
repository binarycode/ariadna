# Ariadna

Simple GNSS navigation device based on ESP32-S3.

## Project Structure

- `firmware/` - Main ESP32-S3 firmware (Xtensa target)
- `gnss-emulator/` - GNSS emulator (WebAssembly target)

## Commands

### firmware

```bash
just firmware::check            # Check compilation
just firmware::test [TEST_NAME] # Run all tests, or specific test/pattern
```

### gnss-emulator

```bash
just gnss-emulator::check            # Check compilation
just gnss-emulator::test [TEST_NAME] # Run all tests, or specific test/pattern
```

## Code Conventions

### Service Architecture

Each service is a module file (e.g., `display.rs`) that:

- Defines the trait (`pub trait I<Name>: Interface { ... }`)
- Declares implementation submodules with conditional compilation
- Re-exports implementations, aliasing `Real<Name>` as `<Name>` at the public API

Implementation files:

- `real_<name>.rs` - hardware/production implementation (`#[cfg(target_arch = "xtensa")]`)
- `null_<name>.rs` - no-op implementation for non-xtensa targets
- `mock_<name>.rs` - mockall mock for testing (`#[cfg(test)]`)

### Naming

- Trait: `I<Name>` (e.g., `IDisplay`, `IGnss`)
- Production struct: `Real<Name>` (re-exported as `<Name>`)
- No-op struct: `Null<Name>` (re-exported as `<Name>` on non-xtensa)
- Mock struct: `Mock<Name>` (only in test builds)
- External crate dependencies: use full path when it prevents confusion (e.g., local vs external types)

### Derives

Each derive on its own line (deviates from standard Rust which groups them):

```rust
#[derive(Debug)]
#[derive(Clone)]
#[derive(Eq, PartialEq)]
pub enum Topic { ... }
```

### Platform-Specific Code

Three-tier pattern for each service:

```rust
#[cfg(test)]
mod mock_display;
#[cfg(not(target_arch = "xtensa"))]
mod null_display;
#[cfg(target_arch = "xtensa")]
mod real_display;

#[cfg(test)]
pub use self::mock_display::MockDisplay;
#[cfg(not(target_arch = "xtensa"))]
pub use self::null_display::NullDisplay as Display;
#[cfg(target_arch = "xtensa")]
pub use self::real_display::RealDisplay as Display;
```

### Testing

- Tests in same file as implementation
- Create `TestModule` using `shaku::module!` macro
- Use `Mock<Name>` with `with_component_override` for dependency injection
