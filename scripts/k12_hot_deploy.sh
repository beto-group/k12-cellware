#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")/.." && pwd)"
HOST="${1:-vps}"
RDIR="${2:-/opt/k12-pure}"
BIN="${K12_PURE_BIN:-$DIR/target/release/k12_pure}"
COLD="${K12_COLD_FILE:-$DIR/k12_cold.k12f}"
T0="$(date +%s)"

[[ -x "$BIN" ]] || { echo "ERROR: binary missing: $BIN" >&2; exit 1; }
[[ -f "$COLD" ]] || { echo "ERROR: cold store missing: $COLD" >&2; exit 1; }

echo "=== 1. Local fast pre-flight ==="
VOUT="$("$BIN" --verify-all "$COLD")"
[[ "$VOUT" == *'"ok":true'* && "$VOUT" == *'"failed":0'* && "$VOUT" == *'"reloaded_failed":0'* ]] || { echo "VERIFY_FAIL: $VOUT" >&2; exit 1; }
TMP="$(mktemp /tmp/k12_hot_XXXXXX)"
trap 'rm -f "$TMP"' EXIT
cp "$COLD" "$TMP"
NOUT="$("$BIN" --call AD12 audit-network --cold "$TMP")"
[[ "$NOUT" == *'"ok":true'* && "$NOUT" == *'"undeclared_calls":[]'* && "$NOUT" == *'"orphan_grids":[]'* ]] || { echo "AUDIT_NET_FAIL: $NOUT" >&2; exit 1; }
HOUT="$("$BIN" --call MT12 headroom-report 12000 --cold "$TMP")"
[[ "$HOUT" == *'"near_cap_count":0'* ]] || { echo "HEADROOM_FAIL: $HOUT" >&2; exit 1; }

echo "=== 2. Upload cold store only (0 cargo, 0 restart) ==="
scp -q -o ConnectTimeout=8 "$COLD" "$HOST:$RDIR/k12_cold.k12f.new"

echo "=== 3. Stamp SG12 lease & atomic hot-swap ==="
ssh -o ConnectTimeout=8 "$HOST" "set -euo pipefail
PID_BEFORE=\$(systemctl show -p MainPID --value k12-pure.service)
SEC=\$(cat '$RDIR/.lease_secret')
'$RDIR/k12_pure' --call MC12 set-lease-mode true \"\\\"\$SEC\\\"\" --cold '$RDIR/k12_cold.k12f.new' >/dev/null
unset SEC
cp -f '$RDIR/k12_cold.k12f' '$RDIR/k12_cold.k12f.bak'
mv -f '$RDIR/k12_cold.k12f.new' '$RDIR/k12_cold.k12f'
PV=\$(curl -fsS --max-time 8 http://127.0.0.1:8092/api/provenance)
PID_AFTER=\$(systemctl show -p MainPID --value k12-pure.service)
TS=\$(systemctl show -p ActiveEnterTimestamp --value k12-pure.service)
[[ \"\$PID_BEFORE\" == \"\$PID_AFTER\" && -n \"\$PID_AFTER\" && \"\$PID_AFTER\" != \"0\" ]] || { echo \"ERROR: PID changed (\$PID_BEFORE -> \$PID_AFTER)\" >&2; exit 1; }
echo \"PID_BEFORE=\$PID_BEFORE PID_AFTER=\$PID_AFTER ActiveSince=\$TS\"
echo \"PROVENANCE=\$PV\"
"
T1="$(date +%s)"
echo "HOT_RELOAD_OK (0s downtime, elapsed=$((T1 - T0))s)"
