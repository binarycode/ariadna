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
    {{ quote(just_executable()) }} --justfile {{ quote(justfile()) }} firmware::build
    wokwi-cli --timeout 30000 --expect-text "boot ok" --fail-text "boot failed" {{ quote(source_directory()) }}
