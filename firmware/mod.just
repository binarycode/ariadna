# Each recipe line is its own shell, so the esp linker is put on PATH on the same line as the command.
# The devbox init_hook only sources the file at shell start, before `just init` has created it.
# The board's serial port for espflash and board-log: set ESPFLASH_PORT to use another one.

export ESPFLASH_PORT := env("ESPFLASH_PORT", "/dev/ttyACM0")

# Build the release firmware
build:
    cd {{ quote(source_directory()) }} && { [ ! -f "$ESPUP_EXPORT_FILE" ] || . "$ESPUP_EXPORT_FILE"; } && cargo build --release

# Run clippy and cargo-deny on the firmware
check:
    cd {{ quote(source_directory()) }} && { [ ! -f "$ESPUP_EXPORT_FILE" ] || . "$ESPUP_EXPORT_FILE"; } && cargo clippy --release -- -D warnings
    cd {{ quote(source_directory()) }} && cargo deny check --config ../deny.toml

# Build, flash the board over USB, then show its log
flash:
    cd {{ quote(source_directory()) }} && { [ ! -f "$ESPUP_EXPORT_FILE" ] || . "$ESPUP_EXPORT_FILE"; } && cargo run --release

# Build, then write the firmware to the board without the monitor (for scripts and agents)
flash-only: build
    espflash flash --chip esp32s3 {{ quote(source_directory() / "target/xtensa-esp32s3-none-elf/release/ariadna-firmware") }}

# Show the log of the board (attaches without a reset, so press RESET to see the boot)
monitor:
    cd {{ quote(source_directory()) }} && espflash monitor --chip esp32s3

# Reset the board and print its log with times, until Ctrl-C or SECONDS (see `board-log --help`)
[positional-arguments]
log *ARGS:
    @board-log "$@"
