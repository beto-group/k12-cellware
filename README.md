# K12 Gridware (`k12-pure` v0.7.2)

[![Verify Release Gate](https://github.com/beto-group/k12-pure/actions/workflows/verify.yml/badge.svg)](https://github.com/beto-group/k12-pure/actions/workflows/verify.yml)

A standalone, zero-dependency, self-modifying **Pure-Grid** neuro-symbolic runtime where every organ, router, multi-function compiler, playground, cartridge validator, blind evaluator, legal surface, paper reader, and MCP server runs as an executable **`<= 12,000 B` S-expression grid capsule** stored inside one deduplicated binary cold store (`k12_cold.k12f`, `K12F v2`).

**Zero `Cargo.toml`, zero `Cargo.lock`, zero `src/lib.rs`, zero `.sh` scripts, zero Python, zero VPS dependency.**  
*Public web chat UI remains withheld until conversational routing/grounding is promoted past testing. Mobile apps (Android/iOS) are planned after initial releases.*

## Key Links
- **Portal:** https://k12.beto.group/
- **Architecture Paper v2.0 (HTML reader):** https://k12.beto.group/paper · Raw: [PAPER.md](PAPER.md)
- **Curated On-Device Sandbox (`CH12` Chess, `RS12` Rust→WASM, `IG12`+`QR12` DNA, `VD12` Media, Prism Drift, `RV12` RISC-V):** https://k12.beto.group/app/
- **License & Terms v8:** [LICENSE.md](LICENSE.md) · https://k12.beto.group/terms
- **Main Site Terms (`BETO.888` MIT Core Releases):** https://www.beto.group/tos
- **Privacy Policy:** https://www.beto.group/privacy

## Measured Footprint (`v0.7.2`)
- **Executable capsules:** **`102` grids** across all **`12/12`** Kathara spheres (`max_capsule_bytes: 11,859 B`, `0` grids over `12,000 B`)
- **Cold store (`k12_cold.k12f`):** **`~2.4 MB`** single file (`>220x` word-lexicon dedup, `~45x` source-lexicon dedup)
- **Browser VM (`k12_vm.wasm`):** **`274 KB`** (`no_std`, zero dependencies, runs offline in browser `CacheStorage`)
- **Stage-0 host kernel (`src/{main,vm,host}.rs`):** **`3,118` non-test LOC**, `std`-only bare `rustc`

## Verified Release Metrics (`v0.7.2`)
- **`BD12 verify-release`:** **`RELEASE_GATE=PASS (100% ZERO-PYTHON)`** (CI verified on Ubuntu & macOS via [verify.yml](.github/workflows/verify.yml); `v0.7.1` fixed Bash 5.2 escaped-quote matching in `BD12_GATE`)
- **Social Link Previews (`v0.7.2`):** Custom `1200x630` monochrome BETO.GROUP PNG thumbnails (`/og/*.png`, `<80 KB` each) + Open Graph (`og:*`), Twitter Card (`summary_large_image`), canonical URL, and `180x180` Apple Touch Icon tags across all 8 routes (`/`, `/paper`, `/terms`, `/app/`, `/app/chess/`, `/app/qr/`, `/app/media/`, `/app/prism/`).
- **`BM12` regression suite:** **`87/87 (100%)`**
- **`RS12` + `RS12_CHK` + `RS12_MOD` + `RS12_B` pure-grid Rust compiler:** ownership/immutability/borrow checking, `while` loops, linear memory (`mem_load`/`mem_store`), **byte memory (`mem_load8`/`mem_store8`)**, and **multi-function cross-calls** → verified `wasm32` (`fib(10)=55`, `mem_sum(5)=15`, 2-fn byte tokenizer `is_ws` + `count_tokens` = `6` in `188 B` WASM), `aarch64`, `rv32i`, and `k12` capsules — live playground at https://k12.beto.group/app/
- **`LB12` + `LB12_B` `100`-case held-out blind eval:** **`93/100 (93%)`**, **`leakage_blocked: 0`** (`math: 30/30`, `rs12: 15/15`, `lm12: 15/15`, `chat_blind: 10/10`, `sec: 14/15`, `nn12: 9/15`) — honest gaps reported without overfitting
- **`LB12_B:run-chat-eval` `100`-prompt offline stress harness:** **`98/100 (98%)`**, **`provenance_leaks: 0`** (`math: 26/26`, `rs12: 12/12`, `chat_core: 10/10`, `docs_lm: 11/12`, `abstain: 19/20`, `adversarial: 20/20`)
- **`PV12` provenance watermark:** **`60/60` bits (`5/5` spots)** blind parity verification + fabric DNA SHA-256
- **`CT12` installable `<= 12 KB` cartridges:** validates size, sphere, tests, protected core list, and forbidden tokens before atomic install
- **`HHJ12` + `HHJ12_W`:** non-banning adaptive honeypot, decoy `/.env` honeytokens, and sector-targeted verifiable micro-work handshake (`4` campaigns)

## Quickstart (Bare `rustc`, Zero Cargo)
```bash
# 1. Build stage-0 kernel (zero Cargo, crates, Python, or .sh)
mkdir -p target/release
rustc --edition 2021 --check-cfg 'cfg(k12_lib)' --check-cfg 'cfg(test)' \
  -C opt-level=3 -C lto=thin -C strip=symbols src/main.rs -o target/release/k12_pure

# 2. Full release gate (102 grids, RS12_MOD tokenizer, LB12 100-case, CT12, LM12, BM12, WASM offline)
./target/release/k12_pure --run BD12 verify-release

# 3. 100-prompt offline conversational stress harness
./target/release/k12_pure --call LB12_B run-chat-eval --cold ./k12_cold.k12f

# 4. Local on-device HTTP server (includes local-only Browser, zero VPS)
./target/release/k12_pure --serve 8092 ./k12_cold.k12f

# 5. Stdio MCP server for AI agents (Claude, Cursor, Antigravity)
./target/release/k12_pure --mcp ./k12_cold.k12f

# 6. Compile 2-function Rust byte-stream tokenizer -> WASM32 purely inside RS12_MOD
./target/release/k12_pure --call RS12_B compile-rust \
  'fn is_ws(b: i64) -> i64 { if b == 32 || b == 10 || b == 9 { 1 } else { 0 } } fn count_tokens(n: i64) -> i64 { let mut i = 0; let mut in_t = 0; let mut c = 0; while i < n { let w = is_ws(mem_load8(i)); c = if w == 0 && in_t == 0 { c + 1 } else { c }; in_t = if w == 1 { 0 } else { 1 }; i = i + 1; } c }' wasm32
```

## Honest Scope Notes
- Public web **chat UI is intentionally withheld** until the `nn12` routing gaps and `100`-prompt eval failures (`d12`, `a10`, `sec14`) are further hardened.
- `LM12` is a compact, deterministic, grounded word-transition generator tuned for on-device zero-VPS recall and abstention — it is **not** a frontier general-purpose LLM replacement.
- `k12_pure --serve` enables direct-IP local browsing only when run on `localhost`/`127.0.0.1`; the public sandbox at https://k12.beto.group/app/ runs strictly in browser WASM.
- Releases ship **desktop CLI + WASM sandbox + MCP + Paper** only (no Android APK or iOS IPA in `v0.7.x`).

## License, Terms & Trademark Notice
See [LICENSE.md](LICENSE.md) and `BETO GROUP LLC (d/b/a BETO.GROUP)` Terms v8 at https://k12.beto.group/terms (`PolyForm-Noncommercial-1.0.0` principles + `ELv2` anti-hosted-service & notice-integrity rules + `W3C TDMRep`, `TDM-Reservation: 1`). Individuals have full noncommercial freedom; commercial, corporate, hosted-service, or government use requires a license from `legal@beto.group`. `BETO.888` Core Releases remain separately licensed under MIT at https://www.beto.group/tos. Privacy Policy: https://www.beto.group/privacy.

*K12 Gridware is a BETO GROUP LLC project; not affiliated with Gridware Technologies Inc., HPC-Gridware GmbH, or Stride, Inc.*
