#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAILED=0

check_forbidden() {
  local label="$1"
  local pattern="$2"
  shift 2
  local files=("$@")
  for f in "${files[@]}"; do
    [ -f "$f" ] || continue
    if grep -E "$pattern" "$f" >/dev/null 2>&1; then
      echo "ERROR [$label]: forbidden dependency found in $f"
      grep -En "$pattern" "$f"
      FAILED=1
    fi
  done
}

# 1. DoToDo-server must not reference web, win, dotodo-client, or dotodo-ui
if [ -d "$ROOT_DIR/DoToDo-server" ]; then
  mapfile -t SERVER_TOMLS < <(find "$ROOT_DIR/DoToDo-server" -name Cargo.toml)
  check_forbidden "server" "DoToDo-web|DoToDo-win|dotodo-client|dotodo-ui" "${SERVER_TOMLS[@]}"
fi

# 2. DoToDo-web must not reference server or win
if [ -d "$ROOT_DIR/DoToDo-web" ]; then
  mapfile -t WEB_TOMLS < <(find "$ROOT_DIR/DoToDo-web" -name Cargo.toml)
  check_forbidden "web" "DoToDo-server|DoToDo-win" "${WEB_TOMLS[@]}"
fi

# 3. DoToDo-win must not reference server or web
if [ -d "$ROOT_DIR/DoToDo-win" ]; then
  mapfile -t WIN_TOMLS < <(find "$ROOT_DIR/DoToDo-win" -name Cargo.toml)
  check_forbidden "win" "DoToDo-server|DoToDo-web" "${WIN_TOMLS[@]}"
fi

# 4. DoToDo-shared must not reference any app crate
if [ -d "$ROOT_DIR/DoToDo-shared" ]; then
  mapfile -t SHARED_TOMLS < <(find "$ROOT_DIR/DoToDo-shared" -name Cargo.toml)
  check_forbidden "shared" "DoToDo-server|DoToDo-web|DoToDo-win" "${SHARED_TOMLS[@]}"

  # protocol and quickadd must stay lightweight (no regex, tokio, sqlx)
  check_forbidden "shared-lightweight" "\b(regex|tokio|sqlx)\b" \
    "$ROOT_DIR/DoToDo-shared/crates/dotodo-protocol/Cargo.toml" \
    "$ROOT_DIR/DoToDo-shared/crates/dotodo-quickadd/Cargo.toml"
fi

# 5. Architectural layer boundary checks (no contract penetration)
if [ -d "$ROOT_DIR/DoToDo-web/app/src/pages" ]; then
  mapfile -t WEB_PAGES < <(find "$ROOT_DIR/DoToDo-web/app/src/pages" -name "*.rs")
  check_forbidden "web-pages-boundary" "dotodo_client|\.client\(|HttpBackend|web_sys::TouchEvent|scroll_top|jiff::|save_snapshot|local_storage|session_storage|<svg" "${WEB_PAGES[@]}"
  for f in "${WEB_PAGES[@]}"; do
    lines=$(wc -l < "$f")
    if [ "$lines" -gt 250 ]; then
      echo "ERROR [web-pages-size]: $f has $lines lines (limit 250)"
      FAILED=1
    fi
  done
fi

if [ -f "$ROOT_DIR/DoToDo-web/app/src/backend.rs" ]; then
  check_forbidden "web-backend-boundary" "pub(\(crate\))? fn client\(" "$ROOT_DIR/DoToDo-web/app/src/backend.rs"
fi

if [ -d "$ROOT_DIR/DoToDo-web/app/src/services" ]; then
  mapfile -t WEB_SERVICES < <(find "$ROOT_DIR/DoToDo-web/app/src/services" -name "*.rs")
  check_forbidden "web-services-boundary" "dotodo_client|ClientError" "${WEB_SERVICES[@]}"
fi

if [ -d "$ROOT_DIR/DoToDo-server/src/store" ]; then
  mapfile -t SERVER_STORE < <(find "$ROOT_DIR/DoToDo-server/src/store" -name "*.rs")
  check_forbidden "server-store-boundary" "SecretBox|redact_secret|build_notification_text|next_allowed_delivery_time|validate_" "${SERVER_STORE[@]}"
fi

if [ -d "$ROOT_DIR/DoToDo-server/src/api" ]; then
  mapfile -t SERVER_API < <(find "$ROOT_DIR/DoToDo-server/src/api" -name "*.rs")
  check_forbidden "server-api-boundary" "hub\.publish|scheduler_wake|list_all_items|filter_view|SqliteStore" "${SERVER_API[@]}"
fi

for dir in service scheduler notify; do
  if [ -d "$ROOT_DIR/DoToDo-server/src/$dir" ]; then
    mapfile -t SRV_FILES < <(find "$ROOT_DIR/DoToDo-server/src/$dir" -name "*.rs")
    check_forbidden "server-${dir}-boundary" "SqliteStore" "${SRV_FILES[@]}"
  fi
done

if [ "$FAILED" -ne 0 ]; then
  echo "Decoupling check FAILED."
  exit 1
fi

echo "Decoupling check PASSED."
