build:
    cd {{ source_directory() }} && cargo build --release

check:
    cd {{ source_directory() }} && cargo clippy --release -- -D warnings
    cd {{ source_directory() }} && cargo deny check --config ../deny.toml

flash:
    cd {{ source_directory() }} && cargo run --release

monitor:
    cd {{ source_directory() }} && espflash monitor --chip esp32s3
