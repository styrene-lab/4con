#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${FOURCON_PLAYTEST_BIN:-$ROOT/target/debug/fourcon-playtest-peer}"
TIMEOUT_SECONDS="${FOURCON_PLAYTEST_TIMEOUT:-30}"
RUN_DIR="$(mktemp -d "${TMPDIR:-/tmp}/4con-e2e-playtest.XXXXXX")"
HOST_LOG="$RUN_DIR/host.log"
JOIN_LOG="$RUN_DIR/join.log"
SUCCESS=0
HOST_PID=""
JOIN_PID=""
WATCHDOG_PID=""

cleanup() {
    [[ -n "$WATCHDOG_PID" ]] && kill "$WATCHDOG_PID" 2>/dev/null || true
    [[ -n "$HOST_PID" ]] && kill "$HOST_PID" 2>/dev/null || true
    [[ -n "$JOIN_PID" ]] && kill "$JOIN_PID" 2>/dev/null || true
    if [[ "$SUCCESS" -eq 1 ]]; then
        rm -rf "$RUN_DIR"
    else
        printf 'Playtest logs retained at %s\n' "$RUN_DIR" >&2
    fi
}
trap cleanup EXIT INT TERM

if [[ -z "${FOURCON_PLAYTEST_BIN:-}" ]]; then
    cargo build --manifest-path "$ROOT/Cargo.toml" --bin fourcon-playtest-peer
fi

"$BIN" host --storage-root "$RUN_DIR/host" >"$HOST_LOG" 2>&1 &
HOST_PID=$!

TICKET=""
for _ in $(seq 1 150); do
    if ! kill -0 "$HOST_PID" 2>/dev/null; then
        printf 'Host exited before producing a ticket.\n' >&2
        cat "$HOST_LOG" >&2
        exit 1
    fi
    TICKET="$(awk '/^PLAYTEST_TICKET / { sub(/^PLAYTEST_TICKET /, ""); print; exit }' "$HOST_LOG")"
    [[ -n "$TICKET" ]] && break
    sleep 0.1
done
if [[ -z "$TICKET" ]]; then
    printf 'Timed out waiting for host ticket.\n' >&2
    cat "$HOST_LOG" >&2
    exit 1
fi

"$BIN" join --ticket "$TICKET" --storage-root "$RUN_DIR/join" >"$JOIN_LOG" 2>&1 &
JOIN_PID=$!

(
    sleep "$TIMEOUT_SECONDS"
    touch "$RUN_DIR/timed-out"
    kill "$HOST_PID" "$JOIN_PID" 2>/dev/null || true
) </dev/null >/dev/null 2>&1 &
WATCHDOG_PID=$!

set +e
wait "$JOIN_PID"
JOIN_STATUS=$?
wait "$HOST_PID"
HOST_STATUS=$?
set -e
kill "$WATCHDOG_PID" 2>/dev/null || true
WATCHDOG_PID=""

if [[ -f "$RUN_DIR/timed-out" ]]; then
    printf 'Playtest exceeded %s seconds.\n' "$TIMEOUT_SECONDS" >&2
    exit 1
fi
if [[ "$HOST_STATUS" -ne 0 || "$JOIN_STATUS" -ne 0 ]]; then
    printf 'Peer failure: host=%s join=%s\n' "$HOST_STATUS" "$JOIN_STATUS" >&2
    cat "$HOST_LOG" >&2
    cat "$JOIN_LOG" >&2
    exit 1
fi

HOST_RESULT="$(awk '/^PLAYTEST_RESULT / { sub(/^PLAYTEST_RESULT /, ""); value=$0 } END { print value }' "$HOST_LOG")"
JOIN_RESULT="$(awk '/^PLAYTEST_RESULT / { sub(/^PLAYTEST_RESULT /, ""); value=$0 } END { print value }' "$JOIN_LOG")"
if [[ -z "$HOST_RESULT" || -z "$JOIN_RESULT" ]]; then
    printf 'A peer omitted its final result.\n' >&2
    exit 1
fi

json_field() {
    local json="$1"
    local field="$2"
    printf '%s\n' "$json" | sed -n "s/.*\"$field\":\"\{0,1\}\([^\",}]*\).*/\1/p"
}

HOST_WINNER="$(json_field "$HOST_RESULT" winner)"
JOIN_WINNER="$(json_field "$JOIN_RESULT" winner)"
HOST_MOVES="$(json_field "$HOST_RESULT" moves)"
JOIN_MOVES="$(json_field "$JOIN_RESULT" moves)"
HOST_DIGEST="$(json_field "$HOST_RESULT" digest)"
JOIN_DIGEST="$(json_field "$JOIN_RESULT" digest)"

if [[ "$HOST_WINNER" != "red" || "$JOIN_WINNER" != "red" || \
      "$HOST_MOVES" != "7" || "$JOIN_MOVES" != "7" || \
      -z "$HOST_DIGEST" || "$HOST_DIGEST" != "$JOIN_DIGEST" ]]; then
    printf 'Peer results diverged.\nHost: %s\nJoin: %s\n' "$HOST_RESULT" "$JOIN_RESULT" >&2
    exit 1
fi

awk '/^PLAYTEST_EVENT / { print }' "$HOST_LOG"
awk '/^PLAYTEST_EVENT / { print }' "$JOIN_LOG"
printf 'PLAYTEST PASS winner=red moves=7 digest=%s\n' "$HOST_DIGEST"
SUCCESS=1
