#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
BIN="${K12_PURE_BIN:-$DIR/target/release/k12_pure}"
COLD="${K12_COLD_FILE:-$DIR/k12_cold.k12f}"

if [[ ! -x "$BIN" ]]; then
  echo "ERROR: binary not found or not executable: $BIN" >&2
  exit 1
fi
if [[ ! -f "$COLD" ]]; then
  echo "ERROR: cold store not found: $COLD" >&2
  exit 1
fi

TMP="$(mktemp /tmp/k12_pure_release_XXXXXX)"
TMP_B="$(mktemp /tmp/k12_pure_mesh_XXXXXX)"
trap 'rm -f "$TMP" "$TMP_B"' EXIT
cp "$COLD" "$TMP"
cp "$COLD" "$TMP_B"

echo "=== 0. Kernel Purity Gate (src/main.rs before #[cfg(test)]) ==="
if [[ -f "$DIR/src/main.rs" ]]; then
  NONTEST="$(awk '/^#\[cfg\(test\)\]/{exit} {print}' "$DIR/src/main.rs")"
  NT_LINES="$(printf '%s\n' "$NONTEST" | wc -l | tr -d ' ')"
  echo "non_test_lines=$NT_LINES"
  [[ "$NT_LINES" -le 2260 ]]
  if printf '%s\n' "$NONTEST" | grep -qE "youtube\.com|googlevideo\.com|youtu\.be|piped\.private|cdninstagram|fbcdn|twimg|tiktokcdn|tikwm|vimeocdn|/api/media/dl|/api/proxy/asset|/api/browser/|/api/studio/|font/woff2|image/webp|application/font-woff|dev\.beto\.group"; then
    echo "ERROR: Kernel Purity Gate failed — forbidden domain/route/MIME literal in non-test src/main.rs" >&2
    exit 1
  fi
  echo "PASS Kernel Purity Gate (0 forbidden strings, $NT_LINES <= 2260 lines)"
fi

echo "=== 1. Canonical --verify-all (native Rust) ==="
VOUT="$("$BIN" --verify-all "$COLD")"
echo "$VOUT"
[[ "$VOUT" == *'"ok":true'* && "$VOUT" == *'"failed":0'* && "$VOUT" == *'"reloaded_failed":0'* ]]

echo "=== 2. Headroom & Sphere Integrity (MT12 + AD12, zero Python) ==="
HOUT="$("$BIN" --call MT12 headroom-report 12000 --cold "$TMP")"
echo "$HOUT"
[[ "$HOUT" == *'"near_cap_count":0'* ]]

AOUT="$("$BIN" --call AD12 audit-all --cold "$TMP")"
echo "$AOUT"
[[ "$AOUT" == *'"ok":true'* && "$AOUT" == *'"missing_spheres":[]'* && "$AOUT" == *'"over_12kb":[]'* ]]

NOUT="$("$BIN" --call AD12 audit-network --cold "$TMP")"
echo "$NOUT"
[[ "$NOUT" == *'"ok":true'* && "$NOUT" == *'"undeclared_calls":[]'* && "$NOUT" == *'"orphan_grids":[]'* ]]

BRFP="$("$BIN" --call BR12_NET rewrite-fast-path https://github.com/rust-lang/rust --cold "$TMP")"
[[ "$BRFP" == *'api.github.com/repos/rust-lang/rust'* ]]
BRSSRF="$("$BIN" --call BR12_NET check-url http://169.254.169.254/latest --cold "$TMP")"
[[ "$BRSSRF" == *'blocked_ssrf_host'* ]]
BRPRIV="$("$BIN" --call BR12_NET check-url https://dev.beto.group/ --cold "$TMP")"
[[ "$BRPRIV" == *'blocked_private_domain'* ]]
BRAD="$("$BIN" --call BR12_NET check-url https://googleads.g.doubleclick.net/pagead/ads --cold "$TMP")"
[[ "$BRAD" == *'blocked_ad_domain'* ]]
BRAD_DOC="$("$BIN" --call BR12_AD prepare-doc https://example.com/ '<head></head><script src="https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"></script><p>ok</p>' '' --cold "$TMP")"
[[ "$BRAD_DOC" == *'"ads_blocked":1'* && "$BRAD_DOC" == *'k12Ads'* && "$BRAD_DOC" == *'__K12_PROXY__'* ]]
BRDNA="$("$BIN" --call BR12_DNA extract-site https://example.org/ '<html><head><title>Smoke</title><meta name="theme-color" content="#114488"></head><body><h1>Smoke</h1><p>Pure UI</p></body></html>' --cold "$TMP")"
[[ "$BRDNA" == *'"#114488"'* && "$BRDNA" == *'"Smoke"'* ]]
BRSKIN="$("$BIN" --call BR12_SKIN render-site "$BRDNA" --cold "$TMP")"
[[ "$BRSKIN" == *'K12 UI'* && "$BRSKIN" == *'id=bSave'* && "$BRSKIN" == *'id=bRaw'* ]]
BRUIH="$("$BIN" --call WB12 handle-http '{"method":"GET","path":"/browser","body":""}' --cold "$TMP")"
[[ "$BRUIH" == *'src=k12-media.js?v='* && "$BRUIH" == *'src=k12-browser.js?v='* && "$BRUIH" == *'k12://offline'* ]]
BRUIB="$("$BIN" --call WB12 handle-http '{"method":"GET","path":"/k12-browser.js","body":""}' --cold "$TMP")"
[[ "$BRUIB" == *'"status":200'* && "$BRUIB" == *'createElement'* && "$BRUIB" == *'k12-pages-v1'* && "$BRUIB" == *'k12://offline'* && "$BRUIB" != *'innerHTML'* ]]
BRUIC="$("$BIN" --call WB12 handle-http '{"method":"GET","path":"/k12-media.js","body":""}' --cold "$TMP")"
[[ "$BRUIC" == *'"status":200'* && "$BRUIC" == *'k12-media-offline-v1'* && "$BRUIC" == *'/api/audio/transcribe'* && "$BRUIC" == *'Load Local'* && "$BRUIC" == *'phone_direct_'* && "$BRUIC" != *'innerHTML'* ]]
PVOUT="$("$BIN" --call PV12 provenance-report --cold "$TMP")"
[[ "$PVOUT" == *'"owner":"BETO.GROUP LLC"'* && "$PVOUT" == *'"fabric_dna_sha256":"'* && "$PVOUT" == *'"ok":true'* ]]
TLPOL="$("$BIN" --call TL12 fetch-policy 'www.youtube.com' --cold "$TMP")"
TLPIP="$("$BIN" --call TL12 fetch-policy 'proxy.piped.private.coffee' --cold "$TMP")"
[[ "$TLPOL" == *'"ipv4":true'* && "$TLPIP" == *'"skip_range":true'* ]]
ASOUT="$("$BIN" --call AS12 parse-captions '<tt><body><div><p begin="0" end="1">Pure grid audio</p></div></body></tt>' --cold "$TMP")"
[[ "$ASOUT" == *'Pure grid audio'* ]]
echo "PASS AD12 audit-network + BR12_NET/AD/DNA/SKIN/UI_B/UI_C + PV12 + TL12 + AS12"

[[ "$("$BIN" --call WA12 wasm-magic-ok AE12 pct-of --cold "$TMP")" == "true" ]]
[[ "$("$BIN" --call RV12 eval-expr-a0 '["a","b"]' '(+ (* a b) 7)' '[6,5]' --cold "$TMP")" == "37" ]]
[[ "$("$BIN" --call HW12 route-node-id distill_8x 8192 true --cold "$TMP")" == '"colab_gpu"' ]]
[[ "$("$BIN" --call AU12 is-ready --cold "$TMP")" == "true" ]]
[[ "$("$BIN" --call ST12 studio-ok --cold "$TMP")" == "true" ]]
[[ "$("$BIN" --call DC12 doc-coupled-ok WA12 --cold "$TMP")" == "true" ]]
[[ "$("$BIN" --call PW12 pwa-ok --cold "$TMP")" == "true" ]]
echo "PASS WA12 binary WASM + RV12 + HW12 + AU12 + ST12 /studio + DC12 docs + PW12 PWA"

echo "=== 3. BM12 Permanent Cross-Grid, SP12, PL12, WA12 & 30-Math Suite ==="
BOUT="$("$BIN" --call BM12 run-suite --cold "$TMP")"
echo "$BOUT"
[[ "$BOUT" == *'"ok":true'* && "$BOUT" == *'"failed":0'* ]]

echo "=== 4. Safety, Leaks, Contracts, Rollback & SG12 Lease Gating ==="
LEAK_OUT="$("$BIN" --call EV12 distill-llm '{"prompt":"x","answer":"https://dev.beto.group"}' false --cold "$TMP")"
[[ "$LEAK_OUT" == *'"ok":false'* ]]
CC_OUT="$("$BIN" --call EV12 patch-grid AE12 round-clean renamed_rc --cold "$TMP")"
[[ "$CC_OUT" == *'"contract_violation"'* ]]
RB_OUT="$("$BIN" --call EV12 patch-grid AE12 '(fn gcd (a b)' '(fn gcd (a b) 999999) (fn gcd_old (a b)' --cold "$TMP")"
[[ "$RB_OUT" == *'"ok":false'* ]]
[[ "$("$BIN" --call AE12 gcd 48 18 --cold "$TMP")" == "6" ]]

"$BIN" --call MC12 set-lease-mode true "gate-sec" --cold "$TMP" >/dev/null
NL_OUT="$("$BIN" --call MC12 handle-control '{"action":"set_fn","prompt":"{\"grid\":\"AE12\",\"fn\":\"z\",\"body\":\"1\"}"}' --cold "$TMP")"
[[ "$NL_OUT" == *'"lease_required"'* ]]
GL="$("$BIN" --call SG12 issue-lease "gate-sec" 9 60 --cold "$TMP")"
GL_OUT="$("$BIN" --call MC12 handle-control "{\"action\":\"set_fn\",\"prompt\":\"{\\\"grid\\\":\\\"SP12\\\",\\\"fn\\\":\\\"ping\\\",\\\"body\\\":\\\"7\\\"}\",\"lease\":$GL}" --cold "$TMP")"
[[ "$GL_OUT" == *'"ok":true'* ]]
"$BIN" --call MC12 set-lease-mode false "gate-sec" --cold "$TMP" >/dev/null
echo "PASS safety + leak rejection + contracts + rollback + SG12 lease gating"

echo "=== 5. PL12 Exec Index, MN12 2-Node Sync, WA12 WAT, SY12_B, SP12 ==="
PL_OUT="$("$BIN" --call PL12 run-best "compute greatest common divisor" '[48,18]' --cold "$TMP")"
[[ "$PL_OUT" == *'"result":6'* ]]

"$BIN" --define SMKTRI12 12 '(grid "SMKTRI12" (sphere 12) (fn area (b h) (/ (* b h) 2.0)) (test "ok" (== (area 3 4) 6)))' --cold "$TMP" >/dev/null
BUN="$("$BIN" --call MN12 export-bundle SMKTRI12 "mesh-sec" 9 120 --cold "$TMP")"
TBUN="${BUN/2.0/9.0}"
[[ "$("$BIN" --call MN12 import-bundle "$TBUN" "mesh-sec" 7 true --cold "$TMP_B")" == *'"sha256_mismatch"'* ]]
[[ "$("$BIN" --call MN12 import-bundle "$BUN" "mesh-sec" 7 true --cold "$TMP_B")" == *'"imported":"SMKTRI12"'* ]]
[[ "$("$BIN" --call SMKTRI12 area 10 6 --cold "$TMP_B")" == "30" ]]

WA_OUT="$("$BIN" --call WA12 compile-fn AE12 pct-of --cold "$TMP")"
[[ "$WA_OUT" == *'f64.mul'* && "$WA_OUT" == *'f64.div'* ]]

PIPE_OUT="$("$BIN" --call SY12_B synth-pipe SMKPIPE12 2 slug '[["<p>  Hi Grid  </p>","hi-grid"],["<b>Pure Run</b>","pure-run"]]' --cold "$TMP")"
[[ "$PIPE_OUT" == *'"ok":true'* && "$("$BIN" --call SMKPIPE12 slug '"<div>  Release Ok  </div>"' --cold "$TMP")" == '"release-ok"' ]]
DP_OUT="$("$BIN" --call SP12 distill-program SMKGEO12 12 vol "w h d" "(* (* w h) d)" smk_vol '[2,3,4]' 24 false --cold "$TMP")"
[[ "$DP_OUT" == *'"ok":true'* && "$("$BIN" --call SMKGEO12 vol 2 3 5 --cold "$TMP")" == "30" ]]
echo "PASS PL12 + MN12 2-node sync + WA12 WAT + SY12_B + SP12"

echo "=== 6. MCP JSON-RPC Smoke (zero Python) ==="
MCP_OUT="$(printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"k12_control","arguments":{"action":"solve_ir","prompt":"twice the sum of 12 and 8"}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"k12_query","arguments":{"prompt":"If 2x + y = 10 and x - y = 2, find x and y"}}}' \
  | "$BIN" --mcp "$TMP")"
LINES="$(printf '%s\n' "$MCP_OUT" | wc -l | tr -d ' ')"
[[ "$LINES" -eq 4 && "$MCP_OUT" == *'x = 4, y = 2'* && "$MCP_OUT" == *'(* 2 (+ 12 8))'* ]]
echo "PASS MCP JSON-RPC (4/4)"

echo "=== RELEASE_GATE=PASS (100% ZERO-PYTHON) ==="
