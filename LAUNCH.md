# Launching `K12 Cellware` (`k12-cellware v0.7.0`)

Everything needed to run, verify, integrate, sync, and extend `K12 Cellware` (`102` executable `<= 12,000 B` grids in one `k12_cold.k12f` + `274 KB` `k12_vm.wasm` + `std`-only bare-`rustc` kernel).

*Covers CLI, MCP, Paper v2.0, and the non-chat on-device WASM sandbox (`Compile RS12`, `Cartridges`, `Bench`, `Docs`, `Inspect`). Public chat UI and mobile apps remain deferred.*

## 1. Plug Into Any MCP Client (Claude / Antigravity / Cursor)
```json
{
  "mcpServers": {
    "k12-cellware": {
      "command": "/ABSOLUTE/PATH/TO/k12_pure",
      "args": ["--mcp", "/ABSOLUTE/PATH/TO/k12_cold.k12f"]
    }
  }
}
```
Exposed tools: `k12_query`, `k12_evolve`, `k12_control`, `k12_distill`, `k12_code_search`, `k12_browser`, `k12_3d`, `k12_ranking`, `k12_telemetry`, `k12_provenance`.

## 2. Install & Validate `<= 12 KB` Cartridges (`CT12`)
```bash
# Emit starter cartridge
./target/release/k12_pure --call CT12 starter-cartridge --cold ./k12_cold.k12f

# Validate and install locally (enforces <=12,000 B, tests, protected core list)
./target/release/k12_pure --call CT12 validate-cartridge '<grid-src>' --cold ./k12_cold.k12f
./target/release/k12_pure --call CT12 install-cartridge '<grid-src>' true --cold ./k12_cold.k12f
```
You can also paste, validate, install, and export cartridges directly inside https://k12.beto.group/app/ (`Cartridges` tab, persisted in browser `CacheStorage`).

## 3. On-Device `LM12` Generation & Training
```bash
./target/release/k12_pure --call LM12 status --cold ./k12_cold.k12f
./target/release/k12_pure --call LM12 generate "pure grid capsules" 16 --cold ./k12_cold.k12f
./target/release/k12_pure --call LM12 train-text "custom domain fact here" 1 true --cold ./k12_cold.k12f
```

## 4. Blind Evaluation Receipts (`LB12` + `LB12_B`)
```bash
./target/release/k12_pure --call LB12 run-blind-eval true --cold ./k12_cold.k12f   # 100 blind cases
./target/release/k12_pure --call LB12_B run-chat-eval --cold ./k12_cold.k12f      # 100-prompt chat stress harness
./target/release/k12_pure --call LB12 latest-receipt --cold ./k12_cold.k12f
```

## 5. Pure-Grid Rust → WASM32 (`RS12` + `RS12_CHK` + `RS12_MOD` + `RS12_B`)
```bash
# Single-fn memory loop
./target/release/k12_pure --call RS12_B compile-rust \
  'fn mem_sum(n: i64) -> i64 { let mut i = 0; while i < n { mem_store(i * 8, i + 1); i = i + 1; } let mut s = 0; let mut j = 0; while j < n { s = s + mem_load(j * 8); j = j + 1; } s }' wasm32

# Multi-function byte-stream tokenizer (cross-fn call + mem_load8)
./target/release/k12_pure --call RS12_B compile-rust \
  'fn is_ws(b: i64) -> i64 { if b == 32 || b == 10 || b == 9 { 1 } else { 0 } } fn count_tokens(n: i64) -> i64 { let mut i = 0; let mut in_t = 0; let mut c = 0; while i < n { let w = is_ws(mem_load8(i)); c = if w == 0 && in_t == 0 { c + 1 } else { c }; in_t = if w == 1 { 0 } else { 1 }; i = i + 1; } c }' wasm32
```
Supports ownership/borrow checks, `while` loops, `mem_load`/`mem_store`, `mem_load8`/`mem_store8`, multi-function cross-calls, and bitwise ops (`&`, `|`, `^`, `<<`, `>>`). Also try it live inside https://k12.beto.group/app/ (`Compile` tab).

## 6. Two-Node Signed Grid Sync (`MN12` Mesh)
```bash
BUNDLE="$(./target/release/k12_pure --call MN12 export-bundle TRI12 "shared-secret" 9 300 --cold node_a.k12f)"
./target/release/k12_pure --call MN12 import-bundle "$BUNDLE" "shared-secret" 7 true --cold node_b.k12f
```

## 7. Remote / Public Deployment Checklist
1. Pass `./target/release/k12_pure --run BD12 verify-release` (`RELEASE_GATE=PASS`).
2. Enable signed capability leases before exposing `--serve`:
   ```bash
   ./target/release/k12_pure --call MC12 set-lease-mode true "<strong-secret>" --cold ./k12_cold.k12f
   ```
3. Distribute only `--pack-public` sanitized `k12_cold.k12f`, `k12_vm.wasm`, `blind_eval_receipt.json`, and `SHA256SUMS.txt`.
4. Live legal & policy endpoints: https://k12.beto.group/terms · https://k12.beto.group/api/terms · https://k12.beto.group/ai.txt · https://k12.beto.group/.well-known/tdmrep.json.
