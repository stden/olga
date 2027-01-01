#!/bin/sh
name=${0##*/}
if [ "$name" = cargo ] && [ -n "$TRACE_RUST" ]; then
    echo "${PWD##*/}: $*" >> "$LOG"
    case "$1" in
        doc) test "$RUSTDOCFLAGS" = "-D warnings" || exit 3 ;;
        check-coverage|llvm-cov) test "$CARGO_TARGET_DIR" = "$PWD/target/llvm-cov-target" || exit 4 ;;
    esac
else
    echo "$name $*" >> "$LOG"
fi
case "$name $1" in
    "cargo llvm-cov")
        case "$FAIL" in
            report) echo broken; exit 0 ;;
            vanished) exit 0 ;;
        esac
        echo "{\"data\":[{\"files\":[{\"filename\":\"a.rs\"}],\"functions\":[{\"filenames\":[\"a.rs\"],\"regions\":[[7,3,7,4,${HITS:-1},0,0,0]]}]}]}" ;;
    "cargo check-coverage") if [ "$FAIL" = vanished ]; then /bin/rm "$0"; fi ;;
    "openssl req") case "$FAIL" in req) echo cert-error >&2; exit 1 ;; no-pkey) /bin/rm "$0" ;; esac ;;
    "openssl pkey") if [ "$FAIL" = pkey ]; then echo key-error >&2; exit 1; fi; printf abc ;;
    "node tests/fixtures/mcp.mjs")
        case "$FAIL" in
            port) echo 0 ;;
            interrupt-mcp) kill -INT "$PPID"; exec /bin/sleep 5 ;;
            *) echo 41234 ;;
        esac ;;
    "systemd-analyze verify") if [ "$FAIL" = service ]; then echo 'Olga-MCP.service failed' >&2; fi ;;
    "npm run"|"node --test"|"node tests/live.e2e.spec.mjs")
        if [ -n "$LIVE_ORIGIN" ]; then
            echo "env $LIVE_ORIGIN $MCP_LOCAL_URL $OLGA_TEST_BOT_BIN $OLGA_TEST_CERT_SPKI $NODE_EXTRA_CA_CERTS" >> "$LOG"
            test -z "$PLAYWRIGHT_BASE_URL$PLAYWRIGHT_CANONICAL_ORIGIN" || exit 3
        fi ;;
esac
if [ "$FAIL" = interrupt ]; then kill -INT "$PPID"; exec /bin/sleep 5; fi
case "$name $*" in "$FAIL"|"$FAIL "*) exit 2 ;; esac
