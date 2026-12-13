smoke:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -z "${WOKWI_CLI_TOKEN:-}" ]; then
        echo "WOKWI_CLI_TOKEN is not set. Create a token at https://wokwi.com/dashboard/ci and export it." >&2
        exit 1
    fi
    {{ quote(just_executable()) }} --justfile {{ quote(justfile()) }} firmware::build
    wokwi-cli --timeout 30000 --expect-text "boot ok" --fail-text "boot failed" {{ quote(source_directory()) }}
