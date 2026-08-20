#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/target/debug/fourcon"
MODE="${1:-}"

usage() {
    printf '%s\n' \
        "Usage:" \
        "  $0 loopback" \
        "  $0 host [port]" \
        "  $0 join <4con1-ticket>"
}

build() {
    cargo build --manifest-path "$ROOT/Cargo.toml" --bin fourcon
}

lan_address() {
    local interface
    interface="$(route -n get default | awk '/interface:/ { print $2; exit }')"
    ipconfig getifaddr "$interface"
}

cleanup() {
    if [[ -n "${HOST_PID:-}" ]]; then
        kill "$HOST_PID" 2>/dev/null || true
        wait "$HOST_PID" 2>/dev/null || true
    fi
    if [[ -n "${RUN_DIR:-}" ]]; then
        rm -rf "$RUN_DIR"
    fi
}

case "$MODE" in
    loopback)
        build
        RUN_DIR="$(mktemp -d "${TMPDIR:-/tmp}/4con-mac-smoke.XXXXXX")"
        HOST_LOG="$RUN_DIR/host.log"
        trap cleanup EXIT INT TERM

        "$BIN" \
            --host "127.0.0.1:0" \
            --storage-root "$RUN_DIR/host" \
            --name "Mac loopback host" >"$HOST_LOG" 2>&1 &
        HOST_PID=$!

        TICKET=""
        for _ in $(seq 1 100); do
            if ! kill -0 "$HOST_PID" 2>/dev/null; then
                cat "$HOST_LOG"
                exit 1
            fi
            TICKET="$(awk '/^4con host ticket: / { sub(/^4con host ticket: /, ""); print; exit }' "$HOST_LOG")"
            [[ -n "$TICKET" ]] && break
            sleep 0.1
        done
        if [[ -z "$TICKET" ]]; then
            printf 'Host did not produce a ticket. Log follows:\n' >&2
            cat "$HOST_LOG" >&2
            exit 1
        fi

        printf 'Loopback host is ready. Starting joiner.\n'
        printf 'In the HOST window, click ACCEPT PEER when it appears.\n'
        printf 'Close the JOIN window or press Ctrl-C here to stop both instances.\n'
        "$BIN" \
            --join "$TICKET" \
            --storage-root "$RUN_DIR/join" \
            --name "Mac loopback joiner"
        ;;
    host)
        build
        PORT="${2:-4242}"
        ADDRESS="$(lan_address)"
        STORAGE_ROOT="${FOURCON_STORAGE_ROOT:-$HOME/Library/Application Support/4con/mac-smoke-host}"
        printf 'Hosting on %s:%s. Allow incoming connections if macOS prompts.\n' "$ADDRESS" "$PORT"
        printf 'Copy the printed 4con1 ticket to the joining Mac.\n'
        exec "$BIN" \
            --host "0.0.0.0:$PORT" \
            --advertise "$ADDRESS:$PORT" \
            --storage-root "$STORAGE_ROOT" \
            --name "4con Mac host"
        ;;
    join)
        [[ $# -eq 2 ]] || {
            usage
            exit 2
        }
        build
        STORAGE_ROOT="${FOURCON_STORAGE_ROOT:-$HOME/Library/Application Support/4con/mac-smoke-join}"
        exec "$BIN" \
            --join "$2" \
            --storage-root "$STORAGE_ROOT" \
            --name "4con Mac joiner"
        ;;
    *)
        usage
        exit 2
        ;;
esac
