# Update the reference images of the ui snapshot tests
bless:
    ARIADNA_BLESS=1 cargo test -p ariadna-ui --test snapshots
