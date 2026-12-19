#!/usr/bin/env bash
# Action: mem_1CiBSxF9KDowZnMwArUpgN
# VP Chains からローカル常駐 club-field (#studio @ [::1]:7879) を操作する薄いラッパー。
# 退避済みバイナリ (~/.local/share/club-field/bin/field) があればビルド待ちゼロで直接呼び、
# 初回 field:up 時のみ隣接 ../club-field から release ビルドしてステージング起動する。
set -euo pipefail

ACTION="${1:-}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SERVICE_HOME="${CLUB_FIELD_SERVICE_HOME:-$HOME}"
STAGED_BIN="${CLUB_FIELD_BIN:-$SERVICE_HOME/.local/share/club-field/bin/field}"

find_club_field_manifest() {
    if [ -n "${CLUB_FIELD_MANIFEST:-}" ]; then
        if [ -f "$CLUB_FIELD_MANIFEST" ]; then
            printf '%s\n' "$CLUB_FIELD_MANIFEST"
            return 0
        fi
        return 1
    fi
    for candidate in \
        "$REPO_ROOT/../club-field/Cargo.toml" \
        "$HOME/repos/club-field/Cargo.toml"
    do
        if [ -n "$candidate" ] && [ -f "$candidate" ]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    return 1
}

case "$ACTION" in
    up)
        if [ -x "$STAGED_BIN" ]; then
            exec "$STAGED_BIN" up -d
        fi
        MANIFEST="$(find_club_field_manifest)" || {
            echo "✗ club-field が見つかりません ($STAGED_BIN または ../club-field/Cargo.toml)" >&2
            exit 1
        }
        echo "→ 初回ステージング: $MANIFEST から release ビルドして #studio を常駐起動します"
        exec cargo run --release --manifest-path "$MANIFEST" --bin field -- up -d
        ;;
    ps)
        if [ -x "$STAGED_BIN" ]; then
            exec "$STAGED_BIN" ps
        fi
        if MANIFEST="$(find_club_field_manifest)"; then
            CANDIDATE_BIN="$(dirname "$MANIFEST")/target/release/field"
            if [ -x "$CANDIDATE_BIN" ] && "$CANDIDATE_BIN" ps --help >/dev/null 2>&1; then
                exec "$CANDIDATE_BIN" ps
            fi
        fi
        echo "field #studio: stopped (not staged yet — run 'field:up' to start)"
        ;;
    down)
        if [ -x "$STAGED_BIN" ]; then
            exec "$STAGED_BIN" down
        fi
        LABEL="${CLUB_FIELD_SERVICE_LABEL:-club.chronista.field}"
        PLIST="$SERVICE_HOME/Library/LaunchAgents/$LABEL.plist"
        launchctl bootout "gui/$(id -u)/$LABEL" >/dev/null 2>&1 || true
        rm -f "$PLIST"
        echo "✓ field stopped (no staged binary at $STAGED_BIN)"
        ;;
    remove)
        if [ -x "$STAGED_BIN" ]; then
            exec "$STAGED_BIN" remove
        fi
        LABEL="${CLUB_FIELD_SERVICE_LABEL:-club.chronista.field}"
        PLIST="$SERVICE_HOME/Library/LaunchAgents/$LABEL.plist"
        SHARE_DIR="$SERVICE_HOME/.local/share/club-field"
        LOG_FILE="$SERVICE_HOME/Library/Logs/club-field.log"
        launchctl bootout "gui/$(id -u)/$LABEL" >/dev/null 2>&1 || true
        rm -f "$PLIST" "$LOG_FILE"
        rm -rf "$SHARE_DIR"
        echo "✓ field removed (cleaned $PLIST, $SHARE_DIR, $LOG_FILE)"
        ;;
    *)
        echo "usage: $0 <up|ps|down|remove>" >&2
        exit 2
        ;;
esac
