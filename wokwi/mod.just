# Build the custom chips to wokwi/build
chips:
    cargo build --release --target wasm32-unknown-unknown -p ariadna-chip-st7796
    mkdir -p {{ quote(source_directory() / "build") }}
    cp {{ quote(justfile_directory() / "target/wasm32-unknown-unknown/release/ariadna_chip_st7796.wasm") }} {{ quote(source_directory() / "build/st7796.chip.wasm") }}
    cp {{ quote(source_directory() / "chips/st7796/chip.json") }} {{ quote(source_directory() / "build/st7796.chip.json") }}

# Build the custom chips and the firmware
build: chips
    {{ quote(just_executable()) }} --justfile {{ quote(justfile()) }} firmware::build

# Boot the firmware in Wokwi and wait for "boot ok". Token: WOKWI_CLI_TOKEN or bws
smoke:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -z "${WOKWI_CLI_TOKEN:-}" ] && command -v bws >/dev/null; then
        WOKWI_CLI_TOKEN="$(bws secret list | jq -r '.[] | select(.key == "wokwi-cli-token") | .value')" || WOKWI_CLI_TOKEN=""
        export WOKWI_CLI_TOKEN
    fi
    if [ -z "${WOKWI_CLI_TOKEN:-}" ]; then
        echo "WOKWI_CLI_TOKEN is not set, and bws has no wokwi-cli-token secret. Create a token at https://wokwi.com/dashboard/ci and export it." >&2
        exit 1
    fi
    {{ quote(just_executable()) }} --justfile {{ quote(justfile()) }} wokwi::build
    wokwi-cli --timeout 30000 --expect-text "boot ok" --fail-text "boot failed" {{ quote(source_directory()) }}
