#!/usr/bin/env bash
set -euo pipefail

# Zero-Python opt-in local/residential headless Chromium plugin for K12_FETCH_PLUGIN.
# Usage: K12_FETCH_PLUGIN=/path/to/k12_cdp_plugin.sh ./k12_pure --serve ...
# Never bypasses CAPTCHAs or anti-bot gates.

URL="${K12_FETCH_URL:-${1:-}}"
METHOD="${K12_FETCH_METHOD:-GET}"
MAX_BYTES="${K12_FETCH_MAX_BYTES:-1200000}"
WAIT_MS="${K12_FETCH_WAIT_MS:-3500}"

if [[ -z "$URL" ]]; then
  echo "missing K12_FETCH_URL" >&2
  exit 2
fi
case "$URL" in
  http://*|https://*) ;;
  *) echo "invalid scheme" >&2; exit 2 ;;
esac

if [[ "$METHOD" == "POST" ]]; then
  BODY="${K12_FETCH_BODY:-}"
  OUT="$(curl -fsSL -i -w $'\n__K12_EFF_URL__%{url_effective}' \
    --max-time 12 --max-filesize "$MAX_BYTES" \
    --proto '=http,https' --proto-redir '=http,https' \
    -X POST -H 'Content-Type: application/json' -d "$BODY" \
    -A 'K12-Pure-BR12/0.5.0' -- "$URL")"
  printf '%s' "$OUT" | head -c "$MAX_BYTES"
  exit 0
fi

CHROME=""
for cand in \
  "${K12_CHROME_BIN:-}" \
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
  "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" \
  "/Applications/Chromium.app/Contents/MacOS/Chromium" \
  "$(command -v chromium 2>/dev/null || true)" \
  "$(command -v chromium-browser 2>/dev/null || true)" \
  "$(command -v google-chrome 2>/dev/null || true)"; do
  if [[ -n "$cand" && -x "$cand" ]]; then
    CHROME="$cand"
    break
  fi
done

if [[ -z "$CHROME" ]]; then
  curl -fsSL -i -w $'\n__K12_EFF_URL__%{url_effective}' \
    --max-time 12 --max-filesize "$MAX_BYTES" \
    --proto '=http,https' --proto-redir '=http,https' \
    -H 'Accept: text/html,application/xhtml+xml,application/json,*/*;q=0.8' \
    -H 'Sec-Fetch-Mode: navigate' \
    -A 'K12-Pure-BR12/0.5.0' -- "$URL" | head -c "$MAX_BYTES"
  exit 0
fi

TMP_DOM="$(mktemp /tmp/k12_cdp_dom_XXXXXX.html)"
trap 'rm -f "$TMP_DOM"' EXIT
"$CHROME" \
  --headless=new \
  --disable-gpu \
  --no-sandbox \
  --disable-extensions \
  --disable-background-networking \
  --dump-dom \
  --virtual-time-budget="$WAIT_MS" \
  -- "$URL" >"$TMP_DOM" 2>/dev/null || true

if [[ ! -s "$TMP_DOM" ]]; then
  echo "empty_dom" >&2
  exit 1
fi

printf 'HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n'
head -c "$((MAX_BYTES - 256))" "$TMP_DOM"
printf '\n__K12_EFF_URL__%s' "$URL"
