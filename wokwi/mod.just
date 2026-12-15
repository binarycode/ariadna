# Build the custom chips to wokwi/build
chips:
    cargo build --release --target wasm32-unknown-unknown -p ariadna-chip-st7796 -p ariadna-chip-gnss -p ariadna-chip-sy6970
    mkdir -p {{ quote(source_directory() / "build") }}
    cp {{ quote(justfile_directory() / "target/wasm32-unknown-unknown/release/ariadna_chip_st7796.wasm") }} {{ quote(source_directory() / "build/st7796.chip.wasm") }}
    cp {{ quote(source_directory() / "chips/st7796/chip.json") }} {{ quote(source_directory() / "build/st7796.chip.json") }}
    cp {{ quote(justfile_directory() / "target/wasm32-unknown-unknown/release/ariadna_chip_gnss.wasm") }} {{ quote(source_directory() / "build/gnss.chip.wasm") }}
    cp {{ quote(source_directory() / "chips/gnss/chip.json") }} {{ quote(source_directory() / "build/gnss.chip.json") }}
    cp {{ quote(justfile_directory() / "target/wasm32-unknown-unknown/release/ariadna_chip_sy6970.wasm") }} {{ quote(source_directory() / "build/sy6970.chip.wasm") }}
    cp {{ quote(source_directory() / "chips/sy6970/chip.json") }} {{ quote(source_directory() / "build/sy6970.chip.json") }}

# Build the custom chips and the firmware
build: chips
    {{ quote(just_executable()) }} --justfile {{ quote(justfile()) }} firmware::build

# Boot the firmware in Wokwi and wait for "boot ok". Token: WOKWI_CLI_TOKEN or bws
smoke: (cli "--timeout" "30000" "--expect-text" "boot ok" "--fail-text" "ERROR")

# Boot in Wokwi and wait for TEXT in the log (spends Wokwi minutes)
expect TEXT: (cli "--timeout" "40000" "--expect-text" TEXT "--fail-text" "ERROR")

# Run a Wokwi scenario from wokwi/scenarios (spends Wokwi minutes)
run SCENARIO: (cli "--timeout" "60000" "--fail-text" "ERROR" "--scenario" ("scenarios/" + SCENARIO + ".yaml"))

# Get the token (WOKWI_CLI_TOKEN, else bws), build, then run wokwi-cli with ARGS on wokwi/
[positional-arguments]
[private]
cli +ARGS:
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
    cd {{ quote(source_directory()) }}
    wokwi-cli "$@" .
