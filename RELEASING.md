# Releasing `K12 Cellware` (`k12-cellware v3.6.0`)

`K12 Cellware` is a standalone **Pure-Grid** neuro-symbolic runtime inside one `K12F v6` cold store (`k12_cold.k12f`, **`260` pre-compiled binary-bytecode `<= 12,000 B` grids**) plus a zero-dependency Stage-0 `rustc` bootstrap (`src/{main,vm,host,llm,voice,raster,vt_abi,sandbox}.rs`).

**Zero `Cargo.toml`, zero `Cargo.lock`, zero `src/lib.rs`, zero `.sh` scripts, zero Python, and zero committed mobile source files.**  
*Releases (`v3.6.0+`) ship native binaries for `linux-x86_64`, `linux-arm64`, `macos-arm64`, and `windows-x86_64.exe`, plus `k12_cold.k12f`, `k12_vm.wasm`, MCP server, and Paper.*

## Bootstrap Stage-0 (Bare `rustc`, Zero Cargo)
```bash
mkdir -p target/release
rustc --edition 2021 --check-cfg 'cfg(k12_lib)' --check-cfg 'cfg(test)' \
  -C opt-level=3 -C lto=thin -C strip=symbols src/main.rs -o target/release/k12_pure
```

## Grid-Driven Build & Gate Commands (`--run`)
```bash
./target/release/k12_pure --run BD12 build-native                    # bare rustc binary + tests
./target/release/k12_pure --run BD12 build-wasm                      # 274 KB offline browser VM
./target/release/k12_pure --run BD12 build-cross                     # static Linux x86_64/arm64 musl
./target/release/k12_pure --run BD12 verify-release                  # full Step 0-7b gate
./target/release/k12_pure --run BD12 hot-deploy vps /opt/k12-cellware    # 0s downtime hot-swap
```

## Sanitized Public Export & Checksums
```bash
./target/release/k12_pure --pack-public ./k12_cold.k12f ./dist/k12_cold.k12f
./target/release/k12_pure --call LB12 latest-receipt --cold ./dist/k12_cold.k12f > ./dist/blind_eval_receipt.json
cp ./k12_vm.wasm ./dist/k12_vm.wasm
(cd ./dist && shasum -a 256 k12_cold.k12f k12_vm.wasm blind_eval_receipt.json > SHA256SUMS.txt)
```
`--pack-public` strips any secret/token/password/private_key entries and sets `MC12.require_lease = true` (fail-closed by default) on the exported copy without mutating live server state. For local trusted development without a lease secret, pass `--unsafe-no-lease` to `--mcp` or `--serve` (in-memory only, logs a warning to `stderr`). See [SECURITY.md](SECURITY.md).

## Enabling Capability Leases for Remote `--serve`
```bash
./target/release/k12_pure --call MC12 set-lease-mode true "<your-secret>" --cold ./k12_cold.k12f
./target/release/k12_pure --call SG12 issue-lease "<your-secret>" 9 3600 --cold ./k12_cold.k12f
```

## Terms & Provenance
Published by `BETO GROUP LLC` under Terms v8 ([LICENSE.md](LICENSE.md), https://k12.beto.group/terms). Every release carries `PV12` fabric DNA SHA-256 and `60/60` blind `NN12` parity watermarks.
