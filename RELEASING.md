# Releasing `k12-pure` (`v0.5.4`)

`k12-pure` is a standalone Pure-Grid neuro-symbolic runtime inside one `K12F v2` cold store (`k12_cold.k12f`, `85` executable `<= 12,288 B` grids) plus a tiny zero-dependency Stage-0 `rustc` bootstrap (`src/{main,vm,host}.rs`).

**Zero `Cargo.toml`, zero `Cargo.lock`, zero `src/lib.rs`, zero `.sh` scripts, zero Python, and zero hand-committed `.java`/`.xml`/`.swift`/`.c`/`.h`/`.plist` files.** Every build, mobile app, compiler, hot-deploy, and release-gate workflow lives inside grids (`BD12`, `BD12_MOB`, `BD12_GATE`, `MB12*`, `RS12*`).

## Bootstrap Stage-0 Once (Bare `rustc`, Zero Cargo)
```bash
mkdir -p target/release
rustc --edition 2021 --check-cfg 'cfg(k12_lib)' --check-cfg 'cfg(test)' \
  -C opt-level=3 -C lto=thin -C strip=symbols src/main.rs -o target/release/k12_pure
```

## Grid-Driven Workflows (`--run`)
```bash
./target/release/k12_pure --run BD12 build-native       # bare rustc binary + 15/15 tests
./target/release/k12_pure --run BD12 build-wasm         # 272 KB offline browser VM (k12_vm.wasm)
./target/release/k12_pure --run BD12 build-cross        # static Linux x86_64/arm64 musl
./target/release/k12_pure --run BD12 build-mobile       # 16KB Android APK + iOS IPA from MB12*
./target/release/k12_pure --run BD12 verify-release     # full Step 0-7 gate (RELEASE_GATE=PASS)
./target/release/k12_pure --run BD12 hot-deploy vps /opt/k12-pure   # 0s downtime hot-swap
```

## Pure-Grid Rust Compiler (`RS12` + `RS12_B`, Zero `rustc`)
```bash
./target/release/k12_pure --call RS12_B compile-rust \
  'fn pick(a: i64, b: i64) -> i64 { let c = a * b; if c > 20 { c + 7 } else { c - 1 } }' wasm32
```
Supports `wasm32`, `aarch64`, `rv32i`, and `k12` capsule targets with ownership/immutability/borrow checking.

## Enabling Capability Leases for Remote `--serve`
```bash
./target/release/k12_pure --call MC12 set-lease-mode true "<your-secret>" --cold ./k12_cold.k12f
./target/release/k12_pure --call SG12 issue-lease "<your-secret>" 9 3600 --cold ./k12_cold.k12f
```
Public client exports (`--pack-public` and `GET /k12-cold.k12f`) automatically strip `secret`/`token`/`password`/`private_key` keys and set `MC12.require_lease = false` on the exported copy without mutating the live server.
