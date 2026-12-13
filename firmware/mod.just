# Each recipe line is its own shell, so the esp linker is put on PATH on the same line as the command.
# The devbox init_hook only sources the file at shell start, before `just init` has created it.

build:
    cd {{ quote(source_directory()) }} && { [ ! -f "$ESPUP_EXPORT_FILE" ] || . "$ESPUP_EXPORT_FILE"; } && cargo build --release

check:
    cd {{ quote(source_directory()) }} && { [ ! -f "$ESPUP_EXPORT_FILE" ] || . "$ESPUP_EXPORT_FILE"; } && cargo clippy --release -- -D warnings
    cd {{ quote(source_directory()) }} && cargo deny check --config ../deny.toml

flash:
    cd {{ quote(source_directory()) }} && { [ ! -f "$ESPUP_EXPORT_FILE" ] || . "$ESPUP_EXPORT_FILE"; } && cargo run --release

monitor:
    cd {{ quote(source_directory()) }} && espflash monitor --chip esp32s3
