# Launching `k12-pure v0.3`

Everything needed to run, integrate, sync, and publish `k12-pure` as a standalone **`1.55 MB`** (`546+ KB` compressed) pure-grid runtime.

## 1. Plug Into Any MCP Client (Claude / Antigravity / Cursor / Custom)
```json
{
  "mcpServers": {
    "k12-pure": {
      "command": "/ABSOLUTE/PATH/TO/k12_pure",
      "args": ["--mcp", "/ABSOLUTE/PATH/TO/k12_cold.k12f"]
    }
  }
}
```
Exposed tools: `k12_query`, `k12_evolve`, `k12_control` (incl. `solve_ir`, `set_fn`, `rm_fn`, `add_test`, `synth_auto`, `mutate_keep`, `split_grid`, `auto_mitosis`, `set_lease_mode`), `k12_distill`, `k12_code_search`, `k12_browser`, `k12_3d`, `k12_ranking`, `k12_telemetry`, `k12_provenance`.

## 2. Two-Node Signed Grid Sync (`MN12` Mesh)
```bash
# Node A exports a SHA-256 verified, SG12-leased <=12KB grid bundle:
BUNDLE="$(./target/release/k12_pure --call MN12 export-bundle TRI12 "shared-secret" 9 300 --cold node_a.k12f)"

# Node B verifies SHA-256 + SG12 lease + MT12 contracts + incoming tests + BM12 regression suite:
./target/release/k12_pure --call MN12 import-bundle "$BUNDLE" "shared-secret" 7 true --cold node_b.k12f
```
Any tampered byte, invalid/expired lease, contract break, or `BM12` regression aborts and rolls back atomically.

## 3. Compile Numeric Grid Functions to WebAssembly Text (`.wat`)
```bash
./target/release/k12_pure --call WA12 compile-fn AE12 pct-of --cold ./k12_cold.k12f
```

## 4. Executable Program Library (`PL12`)
```bash
# Retrieve top-K verified program via CL12 BM25 and execute safely (abstains on unknown domain):
./target/release/k12_pure --call PL12 run-best "compute greatest common divisor" '[48,18]' --cold ./k12_cold.k12f
```

## 5. Turn Real Failures Into Permanent Verified Programs
```bash
# Log a real gap persistently:
./target/release/k12_pure --call CL12 log-gap-saved "<prompt>" "<got>" "<expected>" 6 user_gap --cold ./k12_cold.k12f

# Distill a verified teacher program + auto-register a permanent BM12 case:
./target/release/k12_pure --call SP12 distill-program GEO12 12 box-vol "w h d" "(* (* w h) d)" geo_vol '[3,4,5]' 60 true --cold ./k12_cold.k12f
```

## 6. Remote / Untrusted Deployment Checklist
1. Run `./verify_release.sh` (must print `RELEASE_GATE=PASS (100% ZERO-PYTHON)`).
2. Enable signed capability leases before exposing `--serve`:
   ```bash
   ./target/release/k12_pure --call MC12 set-lease-mode true "<strong-secret>" --cold ./k12_cold.k12f
   ```
3. Distribute tarball + `.sha256` checksum (see [RELEASING.md](RELEASING.md)).
