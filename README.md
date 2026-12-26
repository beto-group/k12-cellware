# K12 Pure (`k12-pure` v0.6.2)

A standalone, zero-dependency, self-modifying **Pure-Grid** neuro-symbolic runtime where every organ, router, compiler, cartridge validator, blind evaluator, legal surface, paper reader, and MCP server runs as an executable **`<= 12,000 B` S-expression grid capsule** stored inside one deduplicated binary cold store (`k12_cold.k12f`, `K12F v2`).

**Zero `Cargo.toml`, zero `Cargo.lock`, zero `src/lib.rs`, zero `.sh` scripts, zero Python, zero VPS dependency.**  
*Public web chat UI is intentionally withheld until fully tested. Mobile apps (Android/iOS) are planned after the initial public release.*

## Key Links
- **Portal:** https://k12.beto.group/
- **Architecture Paper v2.0 (HTML reader):** https://k12.beto.group/paper · Raw: [PAPER.md](PAPER.md)
- **On-Device WASM Sandbox (`Cartridges`, `Bench`, `Docs`, `Inspect`):** https://k12.beto.group/app/
- **License & Terms v8:** [LICENSE.md](LICENSE.md) · https://k12.beto.group/terms
- **Main Site Terms (`BETO.888` MIT Core Releases):** https://www.beto.group/tos
- **Privacy Policy:** https://www.beto.group/privacy

## Measured Footprint (`v0.6.2`)
- **Executable capsules:** **`99` grids** across all **`12/12`** Kathara spheres (`max_capsule_bytes: 11,859 B`, `0` grids over `12,000 B`)
- **Cold store (`k12_cold.k12f`):** **`2.39 MB`** single file (`220x` word-lexicon dedup, `44x` source-lexicon dedup)
- **Browser VM (`k12_vm.wasm`):** **`274 KB`** (`no_std`, zero dependencies, runs offline in browser `CacheStorage`)
- **Stage-0 host kernel (`src/{main,vm,host}.rs`):** **`3,118` non-test LOC**, `std`-only bare `rustc`

## Verified Release Metrics (`v0.6.2`)
- **`BD12 verify-release`:** **`RELEASE_GATE=PASS (100% ZERO-PYTHON)`** (`453/453` unit + `453/453` reload tests, `0` failed, `0` broken conduits/orphans)
- **`BM12` regression suite:** **`87/87 (100%)`**
- **`LB12` 5-suite blind eval:** **`15/15 (100%)`**, **`leakage_blocked: 0`** (`math_blind`, `rs12_blind`, `nn12_blind`, `lm12_blind`, `sec_blind`)
- **`PV12` provenance watermark:** **`60/60` bits (`5/5` spots)** blind parity verification + fabric DNA SHA-256
- **`RS12` + `RS12_CHK` + `RS12_B` pure-grid Rust compiler:** ownership/immutability/borrow checking + `while` loops + linear memory (`mem_load`/`mem_store`) + bitwise ops → verified `wasm32` (`fib(10)=55`, `mem_sum(5)=15`), `aarch64`, `rv32i`, and `k12` capsules
- **`LM12` on-device generator:** `186` docs, `2,490` vocab, `4,005` transitions (`zero_vps: true`, clean out-of-domain abstention)
- **`CT12` installable `<= 12 KB` cartridges:** validates size, sphere, tests, protected core list, and forbidden tokens before atomic install
- **`HHJ12` + `HHJ12_W`:** non-banning adaptive honeypot, decoy `/.env` honeytokens, and sector-targeted verifiable micro-work handshake (`4` campaigns)

## Quickstart (Bare `rustc`, Zero Cargo)
```bash
# 1. Build stage-0 kernel (zero Cargo, crates, Python, or .sh)
mkdir -p target/release
rustc --edition 2021 --check-cfg 'cfg(k12_lib)' --check-cfg 'cfg(test)' \
  -C opt-level=3 -C lto=thin -C strip=symbols src/main.rs -o target/release/k12_pure

# 2. Full release gate (99 grids, RS12 loops+memory, LB12, CT12, LM12, BM12, WASM offline)
./target/release/k12_pure --run BD12 verify-release

# 3. Local on-device HTTP server (includes local-only Browser, zero VPS)
./target/release/k12_pure --serve 8092 ./k12_cold.k12f

# 4. Stdio MCP server for AI agents (Claude, Cursor, Antigravity)
./target/release/k12_pure --mcp ./k12_cold.k12f

# 5. Compile Rust -> WASM32 with pure-grid RS12_B (no rustc invoked)
./target/release/k12_pure --call RS12_B compile-rust \
  'fn fib(n: i64) -> i64 { let mut a = 0; let mut b = 1; let mut i = 0; while i < n { let t = a + b; a = b; b = t; i = i + 1; } a }' wasm32
```

## Honest Scope Notes
- Public web **chat UI is intentionally withheld** until conversational grounding and safety are fully tested.
- `LM12` is a compact, deterministic, grounded word-transition generator tuned for on-device zero-VPS recall and abstention — it is **not** a frontier general-purpose LLM replacement.
- `k12_pure --serve` enables direct-IP local browsing only when run on `localhost`/`127.0.0.1`; the public sandbox at https://k12.beto.group/app/ runs strictly in browser WASM.
- Initial public release ships **desktop CLI + WASM sandbox + MCP + Paper** only (no Android APK or iOS IPA in `v0.6.x`).

## License & Terms
See [LICENSE.md](LICENSE.md) and `BETO GROUP LLC (d/b/a BETO.GROUP)` Terms v8 at https://k12.beto.group/terms (`PolyForm-Noncommercial-1.0.0` principles + `ELv2` anti-hosted-service & notice-integrity rules + `W3C TDMRep`, `TDM-Reservation: 1`). Individuals have full noncommercial freedom; commercial, corporate, hosted-service, or government use requires a license from `legal@beto.group`. `BETO.888` Core Releases remain separately licensed under MIT at https://www.beto.group/tos. Privacy Policy: https://www.beto.group/privacy.
