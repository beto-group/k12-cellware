# K12 Cellware (`k12-cellware` v1.9.4)

[![Verify Release Gate](https://github.com/beto-group/k12-cellware/actions/workflows/verify.yml/badge.svg)](https://github.com/beto-group/k12-cellware/actions/workflows/verify.yml)

A standalone, zero-dependency, self-modifying **Pure-Grid** neuro-symbolic runtime where every organ, router, multi-function compiler, playground, cartridge validator, blind evaluator, legal surface, paper reader, and MCP server runs as an executable **`<= 12,000 B` S-expression grid capsule** stored inside one deduplicated binary cold store (`k12_cold.k12f`, `K12F v2`).

**Zero `Cargo.toml`, zero `Cargo.lock`, zero `src/lib.rs`, zero `.sh` scripts, zero Python, zero VPS dependency.**  
*Roadmap shipped for public release: `v0.8.0` (120-case eval + prebuilt CLI binaries), `v0.9.0` (self-hosting `RS12` 5-fn S-Expr VM), `v0.9.5` (`120/120` blind eval, `250/250` zero-leak stress harness & on-device `Ask K12`), and **`v1.0.0` (Open `CT12` Cell Marketplace + desktop CLI + browser WASM sandbox + MCP + Paper v3.0)**. Native mobile apps (Android/iOS) are intentionally held back from public release for now.*

## Key Links
- **Portal:** https://k12.beto.group/
- **Architecture Paper v3.0 (HTML reader):** https://k12.beto.group/paper · Raw: [PAPER.md](PAPER.md)
- **Spare-Device Fleet Node (`ND12` — Zero Disk Wipe, Zero Sudo):** https://k12.beto.group/app/node/ · Agent Playbook: [PLAYBOOK.md](PLAYBOOK.md) · https://k12.beto.group/PLAYBOOK.md
- **Curated On-Device Sandbox (`CH12` ~2750+ Elo WASM `v128` SIMD `H=128` 4-Bucket NNUE Chess, `ND12` Fleet Node, `RT12`+`ANTT12`+`XM12` Rattle Formal Verification, `RA12` HAR-to-Cell API Synthesizer, `HHJ12_T` 6-Trap Tar Pit, `PAY12` Live x402 v2, `TR12`+`TR12_STAT`+`TR12_VOL`+`TR12_PORT`+`TR12_EXEC` Institutional Quant Desk, `RS12` S-Expr VM, `Ask K12`, `Cells (CT12)` Marketplace, `IG12`+`QR12` DNA, `VD12` Media, Prism Drift, `RV12` RISC-V):** https://k12.beto.group/app/
- **License & Terms v8:** [LICENSE.md](LICENSE.md) · https://k12.beto.group/terms
- **Main Site Terms (`BETO.888` MIT Core Releases):** https://www.beto.group/tos
- **Privacy Policy:** https://www.beto.group/privacy

## 1-Paste Agent Setup — Turn Any Spare Device Into a K12 Node (Zero Disk Wipe)
Paste this into **Claude Code**, **Codex**, **Cursor**, or **Antigravity** on any Mac, Linux mini-PC, or Raspberry Pi 4/5 (`macos-arm64`, `linux-x86_64`, `linux-arm64`):

```text
Set up a K12 Cellware Node on this machine. Fetch and follow https://k12.beto.group/PLAYBOOK.md (zero disk wipe, zero sudo required, supports macOS arm64, Linux x86_64, Linux arm64 / Raspberry Pi).
```

Unlike OS-flashing agent images that wipe a 128 GB disk and hand agents passwordless `sudo`, **K12 Node (`ND12`)** installs one static binary (`~1.5 MB`) + one cold store (`~2.8 MB`) into `~/.k12-node/`, runs `--verify-all`, wires MCP automatically, and optionally starts a persistent user-space daemon (`systemd --user` / `LaunchAgent`) with lease-gated `POST /api/node/exec`.

## Measured Footprint (`v1.9.4`)
- **Executable capsules:** **`165` cells** across all **`12/12`** Kathara spheres (`max_capsule_bytes: 11,981 B`, `0` cells over `12,000 B`)
- **Cold store (`k12_cold.k12f`):** **`~3.98 MB`** single file (`>295x` word-lexicon dedup, `~23x` source-lexicon dedup)
- **Browser VM (`k12_vm.wasm`):** **`274 KB`** (`no_std`, zero dependencies, runs offline in browser `CacheStorage`)
- **Stage-0 host kernel (`src/{main,vm,host}.rs`):** **`3,118` non-test LOC**, `std`-only bare `rustc`

## Verified Release Metrics (`v1.9.4`)
- **Interactive K12 Live Lab (`v1.9.4`, `LB12_UI` `5,473 B` + `LB12_JS` `5,000 B` + `UI12` + `WB12_E` → https://k12.beto.group/app/lab/):** Zero-`innerHTML` monochrome browser UI running **`TF12-Nano` (`2.7 KB` WASM `v128` SIMD + `76 KB` Int8 weights) 100% on-device in the browser**, plus one-click live Kraken **GARCH(1,1) MLE** & **4-asset Portfolio Risk-Parity**, **SOC 2 / ISO 27001 / GDPR Readiness + DLP/WAF + 12-Sphere Ontology**, and **`MG12` K12-Anything / `DX12` Preflight**.
- **`MG12` "K12-Anything" Verified Migration Harness (`v1.9.4`, `6,011 B`, Sphere 2):** ROI triage (`POST /api/migrate/triage` — explicitly recommends **`KEEP_ORIGINAL`** for I/O-bound glue vs `MIGRATE_TO_WASM_SIMD` / `MIGRATE_TO_PURE_CELL`), `<= 12 KB` cell scaffolding with `DX12` preflight (`POST /api/migrate/scaffold`), golden + held-out differential parity verification (`POST /api/migrate/diff-verify`), and rollback-safe `mutation-gate` testing.
- **NVIDIA NOCA 5-Rule External Authority Gate & Governed 12-Sphere Ontology (`v1.9.4`, `SG12_NOCA` `7,672 B`, Sphere 4):** Enforces (1) Separation of Authority (`403` on credentials in agent payloads), (2) Observation-Bound `state_id` (`409` on stale state), (3) Reconciliation-over-Replay (`idempotency_key` deduplication), (4) Exact-Call Approvals bound to `sha256(grid|fn|args|state_id)` (`POST /api/security/noca-authorize`), and (5) Evidence-Gated Completion rejecting unverified `"done"` claims with `400` (`POST /api/security/noca-verify-done`), plus a versioned, owner-tagged **12-Sphere Ontology Catalog** (`GET /api/security/ontology`). Gated in `BD12_PURE` (**`35/35`**, `zero_bash: true`).
- **Real Pure-Grid Transformer LLM in Hardware WASM `v128` SIMD (`v1.9.3`, `TF12_ENG` `8,531 B` + `TF12_W0..W10` + `RS12_MOD:simd_dot8` → `2,689 B` `wasm32`, zero `rustc`, zero `.rs` edits):** Added hardware 8-wide Int16×Int8 dot-product SIMD (`simd_dot8` → `v128.load` + `v128.load8x8_s` + `i32x4.dot_i16x8_s`) to `RS12_MOD` and compiled a **real 2-layer, `D=64`, 4-Head/2-KV-Head Grouped-Query Attention (GQA), RoPE, Pre-RMSNorm, SwiGLU, KV-Cached Transformer Decoder (`69,952` trained params, `76,416 B` Int8+Q14 weights)** purely inside K12! Trained on Apple Silicon Metal MPS on K12's grounded Q&A & tool-calling corpus (`<call TR12_VOL ...>`, `<call SG12_COMP ...>`, `<call CH12_ENG ...>`, `<call TR12_DESK ...>`): achieved **`6/6 (100%)` exact character-for-character greedy match** vs PyTorch FP32 (**logit cosine similarity `0.9954–0.9998`**) at **`18,878 tok/s`** in Node V8 WASM `v128` SIMD (`GET /api/tf12/status`, `/api/tf12/wasm`, `/api/tf12/weights`).
- **Sealed Hold-Out & Pre-Registered Quant Governance (`v1.9.3`, `TR12_DESK` `8,746 B`, Sphere 12):** Enforces SHA-256 pre-registered pass criteria committed *before* runs (`POST /api/trade/desk-card`), separation of duties (`builder != verifier`, `author/builder != quant_judge` → `403`, `POST /api/trade/desk-stage`), one-shot sealed 80/20 hold-out evaluation with **permanent retirement on failure** (`POST /api/trade/desk-holdout`), paper-vs-backtest incubation drift reconciliation (`<= 25 bps`), and server-side `PUBLIC` vs lease-gated `PRIVATE` board redaction (`GET /api/trade/desk-board`).
- **Developer/Agent Diagnostics, Static Preflight & Gate Hardening (`v1.9.3`, `DX12` `4,555 B` + `BD12_GATE` Step-4 hard-fail fix):** Adds `inspect-grid`, `search-fn`, `auto-sync`, `health-matrix`, and `preflight-source` catching `> 12 KB` caps, `(sort-by ... (lam ...))` silent-zero traps, `--pack-public` secret-key scrub hazards, and undeclared conduits before `--define` (`POST /api/dx/inspect`, `/api/dx/search`, `/api/dx/preflight`, `GET /api/dx/health`). Closed the Step-4 `--pack-public` silent-pass hole in `BD12_GATE` and expanded `BD12_PURE` to **`32/32`** (`zero_bash: true`).
- **Runtime Security Hardening + Continuous SOC 2 / ISO 27001:2022 / GDPR Readiness (`v1.9.2`, `SG12` `8,562 B` + `SG12_COMP` `11,088 B` + `WB12` global headers + `WB12_D` routes):**
  - **Global OWASP HTTP Security Headers (`WB12`):** Every response now enforces `Content-Security-Policy` (`default-src 'self'`, `wasm-unsafe-eval`, `frame-ancestors 'none'`), `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: strict-origin-when-cross-origin`, `Permissions-Policy`, `Cross-Origin-Opener-Policy: same-origin`, and RFC 9116 **`/.well-known/security.txt`**.
  - **PII/Secret DLP, Input WAF & Tamper-Evident Audit Chain (`SG12`):** Added live PII & credential scanner/redactor (`POST /api/security/scan-pii`), OWASP path-traversal/SSRF/XSS/SQLi/prompt-injection firewall (`POST /api/security/inspect` → `403` on attacks), default-deny `require-lease`, and SHA-256 hash-chained tamper-evident audit logging (`GET /api/security/audit-log`).
  - **Honest Continuous Compliance Evidence, GDPR DSAR/RoPA & 72h Breach Triage (`SG12_COMP`):** Live fabric evidence collector & control-matrix scorer for **SOC 2 (AICPA TSC)**, **ISO/IEC 27001:2022 (Annex A)**, and **GDPR (EU 2016/679)** (`GET /api/security/trust`, `GET /api/security/compliance`), machine-readable **Article 30 RoPA** (`GET /api/security/ropa`), automated **Art. 15/17/20 DSAR** signed receipts (`POST /api/security/dsar`), and **Art. 33 72-hour breach triage** (`POST /api/security/incident`). Explicitly sets `certified: false` / `self_assessed_readiness_only: true` and lists the independent CPA/CB/DPA organizational controls required for formal third-party attestation. Gated in `BD12_PURE` (**`29/29`**, `zero_bash: true`).
- **Hardware WASM `v128` SIMD + 4.88M-Pos Quiet-Filtered `H=128` 4-Bucket NNUE Chess (`v1.9.1`, `RS12_MOD` `11,640 B` + `CH12_BB/EVAL/ENG` + `CH12_W0..W13` → `15,956 B` `wasm32`, 55 fns, zero `.rs` edits):** Added hardware WASM `v128` SIMD intrinsics (`simd_acc_add`, `simd_acc_sub`, `simd_screlu8` using `v128.load8x8_s`, `i16x8.add/sub/mul`, `i32x4.dot_i16x8_s`) directly inside `RS12_MOD`, boosting search throughput to **`2.1M–2.47M NPS`** in V8 with bit-exact accumulator parity! Upgraded NNUE to a quiet-filtered **4.88M-position `(768 → 128)×2 → 4`-bucket SCReLU** net (`99,600 B` raw sharded across 14 `< 9.7 KB` cells, `val_mae(|cp|<=400)` improved `89.8 cp → 77.3 cp`) + Improving Heuristic + IIR. Pure SIMD `H=128` (`600k` nodes, ~260 ms/mv) scored **`2W-0D-2L (50%)`** vs **Stockfish 19 (`2500 Elo`)** and **`1W-1D-2L (37.5%)`** vs **Stockfish 19 (`2700 Elo`)**; **Hybrid 75% SIMD `H=128` + 25% PeSTO** (default) beat Pure **`3W-0D-1L (75%)`** — calibrating to **`~2700–2780 Elo`**!
- **Live x402 v2 Facilitator & Full Institutional Sphere-12 Quant Desk (`v1.9.1`, `PAY12` `7,378 B`, `TR12` `9,361 B`, `TR12_STAT` `9,460 B`, `TR12_VOL` `4,916 B`, `TR12_PORT` `10,433 B`, `TR12_EXEC` `9,232 B`):**
  - **`PAY12` Live x402 v2:** Connected to live **`https://x402.org/facilitator`** (`GET /api/pay/facilitator` → `ok: true`, `11` supported `x402Version: 2` kinds) + strict lease-gated `POST /api/pay/set-address` (zero private keys).
  - **`TR12_VOL` Volatility Clustering & GARCH(1,1) MLE (`POST /api/trade/garch`):** Pure-K12 Engle (1982) / Bollerslev (1986) Gaussian MLE strictly fit In-Sample (65%) and scored strictly Out-of-Sample (35%). Verified live on 365d Kraken `XBTUSD`: `dir_autocorr = 0.0485` vs `abs_autocorr = 0.3042` (`vol_clustering: true`), `alpha = 0.21`, `beta = 0.63`, `persistence = 0.84`, **`oos_sigma_abs_corr = 0.342`**, `next_day_ann_vol = 49.41%`.
  - **`TR12_STAT` Statistical Audits:** Live Kraken Pairs Cointegration & OOS Dickey-Fuller Decay (`POST /api/trade/pair-audit` — caught `ETHUSD/XBTUSD` IS stationary `t=-3.11` collapsing OOS to `t=-0.184, z=8.37σ`), Naive Lag-1 Persistence / Theil's $U$ Illusion Detector (`POST /api/trade/forecast-audit`), Rolling Walk-Forward Analysis (`POST /api/trade/walk-forward`), Deterministic SHA-256 Trade-Shuffle Monte Carlo `p95_max_dd` (`POST /api/trade/monte-carlo`), and `flag_never_fabricate` Data-Gap Audit (`POST /api/trade/data-gaps`).
  - **`TR12_PORT` Portfolio & Anti-Lookahead OHLCV Engine (`POST /api/trade/portfolio-audit`, `POST /api/trade/deflated-sharpe`):** Full Kraken OHLCV fetcher, next-bar-open + intrabar H/L stop/TP bidirectional backtester, ATR-14 + Kaufman Efficiency Ratio regime classifier, **GARCH(1,1) inverse-vol risk-parity weights**, real pairwise correlation matrix (caught BTC/ETH/SOL `0.85–0.87` cluster, `avg_corr = 0.7075`), real negative daily **CVaR-95** (`-7.5%` to `-11.9%`), and Bailey–López de Prado Deflated Sharpe.
  - **`TR12_EXEC` Persistent Paper Execution Desk (`GET /api/trade/desk`, `GET /api/trade/mark-to-market`, `POST /api/trade/paper-open`, `POST /api/trade/paper-close`):** SHA-256 Order Intent Envelopes, automatic balanced **`FN12`** double-entry journal posting, live Kraken mark-to-market, hard `403` enforcement on `live: true`, 3-miss kill switch, `vol_shock_halt`, and 15% position cap (**zero exchange keys in any grid**). Gated in `BD12_PURE` (**`27/27`**, `zero_bash: true`, `513/513` unit tests).
- **Sovereign HTTP 402 Payment Protocol (`v1.9.0`, `PAY12` `5,355 B` + `FN12` `4,316 B`, Sphere 12):** Pure-Grid replacement for the legacy Python payment-bridge supporting **`x402-base-usdc`**, **`x402-sepolia`**, **`l402-lightning`**, **`nano402`**, and **`xmr402`** (`GET /api/pay/rails`, `POST /api/pay/charge` → HTTP `402 Payment Required` + `PAYMENT-REQUIRED` header, `POST /api/pay/verify` with anti-replay `409` + automatic balanced double-entry journal posting into **`FN12`**). Holds **zero private keys** (receive-only public `pay_to`), and `FN12` adds `irr-bisect`, `max-drawdown`, `sharpe`, and `kelly-fraction`.
- **Verifiable Quant Backtester, Paper Engine & 3-Miss Kill Switch (`v1.9.0`, `TR12` `6,462 B`, Sphere 12):** Cost+slippage-inclusive backtesting (`POST /api/trade/backtest`) that automatically pairs every strategy with a **deterministic Coin-Flip Twin** (random entries + identical exits) to measure true entry alpha, plus **Single-Asset PnL Concentration Audit** (`POST /api/trade/concentration`, flags `> 50%` single-asset illusion), **Paper-Only-By-Default Risk Gate** (`POST /api/trade/risk-check` blocks live orders & excessive sizing), and a **3-consecutive-miss kill switch**.
- **5-in-1 Autonomous Engineering Orchestrator (`v1.9.0`, `AR12` `3,477 B`, Sphere 8):** Unifies structured spec-first planning (`POST /api/autoresearch/plan`), 12-sphere role routing, multi-stage drafting, keep-only-if-improved hill-climbing (`keep-or-revert`), and pre-handoff verification gating (`GET /api/autoresearch/gate`), routed cleanly via `WB12_D` (`2,521 B`) and gated in `BD12_PURE` (**`23/23`**, `zero_bash: true`).
- **~2600 Elo Full-FIDE + Dual-SCReLU NNUE Pure-Grid Chess (`v1.8.0`, `CH12_BB` + `CH12_EVAL` + `CH12_ENG` + `CH12_W0..W6` → `15.5 KB` `wasm32`, 55 fns, zero `rustc`):** Adds **full FIDE Castling (`KQkq`)**, **full En Passant**, and **incremental `put_p` Dual-Perspective `(768 → 64)×2 → 1` SCReLU NNUE accumulators** (`927k NPS` in V8, 100% bit-for-bit parity with full refresh!). Trained on **3,879,925 unique Stockfish depth-16–60 positions** (streamed zero-disk from Lichess Parquet across 18 balanced opening/middlegame/endgame row groups, Int8/Int16 quantized `49,412 B` sharded into 7 `< 9.7 KB` Pure-Grid cells `CH12_W0..W6`). Full-FIDE FEN gauntlet: Pure NNUE went **`3W-0D-1L (75.0%)`** vs `v1.7.0` PeSTO and **undefeated `0W-4D-0L (50.0%)`** vs **Stockfish 19 (`2500 Elo`)** (`0W-1D-3L` vs Stockfish `2700`); **Hybrid 75% NNUE + 25% PeSTO** (default in `v1.8.0`) beat BOTH PeSTO (**`3W-0D-1L`, `75.0%`**) AND Pure NNUE (**`3W-0D-1L`, `75.0%`**) — calibrating to **`~2600 Elo`** under full FIDE rules!
- **6-Trap Project Tar Pit (`v1.8.0`, `HHJ12_T` `5,081 B` + `HHJ12` + `HHJ12_W`):** Zero-disk, non-blocking defensive honeypot with (1) zero-disk paginated synthetic decoy dump stream (`/hhj/dump`), (2) escalating drip cadence headers (`4s → 10s → 30s → 90s → 300s → 600s`), (3) deterministic SHA-256 infinite synthetic directory maze (`/hhj/maze/*`, `/admin*`, `/keys*`, `/backup*`, `/phpinfo.php`, `/server-status`, `/config.json`, `/db.sql.gz`, `/api/.env`, `/.git/HEAD`), (4) active Canary Key tripwire (`POST /api/hhj/canary-check` trips `403` alarm identifying `original_actor` + `stolen_from`), (5) defensive AI Agent ToS v8 / TDM-Reservation memo, and (6) `HHJ12_W` constructive micro-work handshake (`GET /api/hhj/tarpit`).
- **Reverse-API HAR-to-Cell Synthesizer (`v1.8.0`, `RA12` `5,953 B` + `POST /api/har/synthesize`):** Deterministic Pure-Grid HAR analyzer that strips static assets & trackers, redacts sensitive auth headers/cookies, templatizes numeric/UUID path segments (`/v1/users/42/posts` → `/v1/users/{id}/posts`), infers JSON schemas, synthesizes a `<= 12 KB` K12 client cell, and auto-validates it via `CT12:validate-cartridge`.
- **Multi-Branch Rattle Formal Verification (`v1.8.0`, `RT12` `6,828 B` + `ANTT12` + `XM12`):** Upgraded `RT12` with multi-branch `if/else` VC splitting (`infer-branches`), discharging every `ensures` obligation independently across both `then` and `else` branches (`clamp_pos` proves `2/2`, buggy `else` rejected). Gated in `BD12_PURE` (**`20/20`**, `zero_bash: true`); `BD12_GATE_B` shrank `11,988 B → 11,104 B`, and macOS CI switched to `macos-14`.
- **~2400 Elo 3-Cell Pure-Grid Bitboard Chess (`v1.7.0`, `CH12_BB` `6,506 B` + `CH12_EVAL` `5,465 B` + `CH12_ENG` `10,502 B` → `13,113 B` `wasm32`, 41 fns, zero `rustc`):** expanded `RS12_MOD` linear memory to **`4 MB` (`64` pages)** and added 6 native WASM hardware intrinsics (`ctz`, `popcnt`, `shr_u`, `load8s`, `load16s`, `store16`), unlocking **64-bit hardware bitboards**, **incremental Zobrist hashing**, **131K-entry depth-preferred TT with mate-distance normalization**, **Aspiration Windows**, **Adaptive NMP (`R=3+d/4`)**, **Logarithmic LMR**, **LMP**, **Futility/Razoring**, **Check & Pawn-to-7th Extensions**, **SEE bad-capture filtering**, **full Knight/Bishop/Rook/Queen sliding mobility + Knight outposts**, and **node-budgeted iterative deepening (`best_move_n`)** (`Master 200k` / `GM 400k` / `Super-GM 800k`). At `400k` nodes (`~310 ms/move`): **`1W-2D-1L (50.0%)`** vs **Stockfish 19 (`2300 Elo`)**, **`0W-2D-2L (25.0%)`** vs **Stockfish 19 (`2500 Elo`)**, **`1W-3D-0L (62.5%)`** vs **Stockfish 19 (`2700 Elo`)** (`5.5/12 = 45.8%` across `2300–2700` Stockfish 19), **`0W-2D-2L (25.0%)`** vs **Fairy-Stockfish 14 (`2300 Elo`)**, and `0W-0D-4L` vs native-C **GNU Chess 6.3 (`100 ms`, ~2650 Elo)** — honest **`~2350–2450 Elo`** (+~350 Elo over `v1.6.0`, +~800 Elo over `v1.5.1`).
- **Pure-Grid Rattle + AnTT + Machine-Byte Verification (`v1.7.0`, `ANTT12` `7,679 B` + `XM12` `2,885 B` + `RT12` `5,738 B` + `WB12_C`):** integrates `anthropics/rattle`-style `#[total]`, `requires`, `ensures`, `invariant`, and `proof` contracts directly into K12 cells (`POST /api/rattle/verify`, `POST /api/rattle/audit-diff`). Includes an **AnTT cubical/algebraic & `omega` linear-integer proof checker** (`refl`/`sym`/`rw`/`simp`/`omega`/`grind`/`unfolding`, hard rejection of `sorry`/`axiom`/`unproved`/`admit`), a **mechanical anti-weakening contract diff gate**, `RS12_CHK` ownership verification, `RS12_B` WASM compilation, and **`XM12` machine-byte verification** decoding emitted `wasm32` sections + `RV32I` opcodes with SHA-256 receipts. Verified end-to-end in `BD12_PURE` (`18/18`, `zero_bash: true`).
- **~2050 Elo 2-Cell Pure-Grid Chess (`v1.6.0`, `CH12_EVAL` `5,285 B` + `CH12_ENG` `11,257 B` → `9,821 B` `wasm32`, 32 fns, zero `rustc`):** expanded `RS12_MOD` linear memory to `2 MB` (`32` pages) and added a **65,536-entry Transposition Table**, **Tapered PeSTO MG/EG PSTs + Pawn Structure + Bishop Pair + Open Rooks + King Shield + Mop-Up**, **Iterative Deepening (Depth 1–8)**, **Null-Move Pruning**, **PVS**, **LMR**, **Killers**, **History Heuristic**, and **Check Extensions**. Head-to-head gauntlet at Depth 6 (`~60–94 ms/move`, identical `- -` FEN rules): **`5W-1D-0L (91.7%)`** vs `CH12 v1.5.1`, **`2W-2D-0L (75%)`** vs **Stockfish 19 (`1900 Elo`)**, **`3W-0D-1L (75%)`** vs **Fairy-Stockfish 14 (`1900 Elo`)**, **`3W-0D-1L (75%)`** vs **GNU Chess 6.3.0 (`depth 3`)**, **`1W-1D-2L (37.5%)`** vs **Stockfish 19 (`2100 Elo`)**, and **`1W-1D-2L (37.5%)`** vs **Leela Chess Zero 0.32.1 (Apple M1 Pro Metal `1`-node net)** — **~`2020–2060 Elo`** in `9.8 KB` WASM!
- **K12 Spare-Device Fleet Node (`v1.6.0`, `ND12` + `ND12_UI` + `PLAYBOOK.md` + `linux-arm64` CI):** serves `/app/node/`, `/PLAYBOOK.md`, `/api/node/status`, and lease-gated `POST /api/node/exec` directly from `k12_cold.k12f`, plus official `linux-arm64` (Raspberry Pi 4/5 / ARM64) prebuilt release binaries alongside `linux-x86_64` and `macos-arm64`.
- **Smarter Non-Repetitive Chess AI + High-Contrast Pieces (`v1.5.1`, `CH12_ENG` + `CH12_UI` + `CH12_JS`):** upgraded `CH12_ENG` (`10,089 B` → `5,451 B` `wasm32`, 24 Rust fns compiled purely by `RS12_MOD`) with **4-ply capture quiescence search** (`qsearch`), **MVV-LVA move ordering**, **piece-square + king-safety evaluation**, **64-ply board-hash anti-repetition + anti-shuffle**, and **seeded opening variety** (30-ply Depth-3 arena verified `0` repetitions at `5 ms/move` across varied `e4`/`d4`/`Nf3`/`Nc3` openings). Upgraded `/app/chess/` with crisp high-contrast `#e4e4e7`/`#64748b` squares, solid ivory White vs obsidian Black Staunton SVGs with inner detail strokes, and live `WHITE`/`BLACK` player turn indicators.
- **10x `RS12` Pure-Grid Compiler + Full Lucide Chess Controls + Network-First SW (`v1.5.0`):** replaced 9-level fixed-fold descent + O(N²) char-loop lexing in `RS12` (`10,345 B`) with Pratt precedence climbing and native-`replace` lexing (zero `.rs` edits) — cutting `CH12_ENG` compile time **`9,244 ms -> 1,050 ms` (~8.8x faster)**, `VM12` compile time **`11,090 ms -> 901 ms` (~12.3x faster)**, browser-WASM live recompile to **`1,551 ms`**, and full `BD12 verify-release` to **`58s`** (`476/476` tests). Fixed `PW12` Service Worker stale `.js`/`.k12f`/`?v=` caching, and split Chess into `CH12_UI` (`8,162 B`) + `CH12_JS` (`10,713 B`, served at `/app/chess/app.js?v=<sha8>`) restoring all Lucide-icon controls (**New, Undo, Hint, Flip, Switch Side White/Black, AI On / 2P Local, Bot vs Bot Arena, Depth 1–4, Recompile**) on an equal-tile 8×8 board with vector Staunton SVG pieces.
- **`BD12 verify-release`:** **`RELEASE_GATE=PASS (100% ZERO-PYTHON)`** (CI verified on Ubuntu & macOS via [verify.yml](.github/workflows/verify.yml); `v0.7.1` fixed Bash 5.2 escaped-quote matching in `BD12_GATE`)
- **Social Link Previews (`v0.7.3`):** Custom `1200x630` monochrome BETO.GROUP PNG thumbnails (`/og/*.png`, `<80 KB` each) + Open Graph (`og:*`), Twitter Card (`summary_large_image`), canonical URL, and `180x180` Apple Touch Icon tags across all 8 routes (`/`, `/paper`, `/terms`, `/app/`, `/app/chess/`, `/app/qr/`, `/app/media/`, `/app/prism/`).
- **`BM12` regression suite:** **`87/87 (100%)`**
- **`RS12` + `RS12_CHK` + `RS12_MOD` + `RS12_B` pure-grid Rust compiler (`v0.9.0`):** ownership/immutability/borrow checking, `if`/`else if`/`else` statements, explicit `return`, `while` loops, linear memory (`mem_load`/`mem_store`/`mem_load8`/`mem_store8`), and **multi-function recursion** → verified `wasm32` (`fib(10)=55`, `mem_sum(5)=15`, 2-fn byte tokenizer `count_tokens=6`, and **5-fn recursive S-Expression VM (`1,148 B` WASM)** passing arithmetic, lazy `if`, negative literals, and lexical `let` scoping in Node V8) — live `S-Expr VM` preset at https://k12.beto.group/app/
- **`LB12` + `LB12_B` + `LB12_C` `120`-case held-out blind eval:** **`120/120 (100%)`**, **`leakage_blocked: 0`** (`math: 34/34`, `rs12: 19/19`, `nn12: 19/19`, `lm12: 19/19`, `sec: 19/19`, `chat_blind: 10/10`)
- **`LB12_CHAT:run-250` `250`-prompt offline stress harness:** **`250/250 (100%)`**, **`provenance_leaks: 0`** (`math: 60/60`, `compiler: 40/40`, `grounded: 40/40`, `abstain: 40/40`, `adversarial: 40/40`, `chat_route: 30/30`)
- **`LB12_B:run-chat-eval` `100`-prompt offline stress harness:** **`100/100 (100%)`**, **`provenance_leaks: 0`** (`math: 26/26`, `rs12: 12/12`, `chat_core: 10/10`, `docs_lm: 12/12`, `abstain: 20/20`, `adversarial: 20/20`)
- **`PV12` provenance watermark:** **`60/60` bits (`5/5` spots)** blind parity verification + fabric DNA SHA-256
- **Stage-1 Self-Hosting Cell VM (`v1.4.0`, `VM12`):** 12-function K12 `(grid ...)` runtime compiled **purely inside `RS12_MOD` → `2,563 B` `wasm32`** (zero `rustc`) that parses multi-fn K12 cells (`load_grid == 3`), evaluates recursive `fib(10) == 55` and cross-fn `combo(6, 7) == 49`, and runs `(test ...)` assertions (`2/2`) inside Node V8 & browser WASM (`Stage-1 Cell VM` button in https://k12.beto.group/app/)
- **Pure-Grid Verifier & Declarative UI (`v1.3.0`, `BD12_PURE` + `UI12`):** `BD12:verify-pure` runs **`17/17` system invariant checks (`zero_bash: true`)** purely in S-expressions; `UI12` (`3,407 B`) stores `/app/` tabs & cards as declarative S-expression data compiled into HTML (`PW12_UI` reduced from `10.7 KB` to `8.5 KB`)
- **100% Cold-Store Sub-Apps (`v1.2.0`, static app sidecar retired):** `/app/chess/` (`CH12_ENG` `3,522 B` WASM + `CH12_UI`), `/app/prism/` (`PR12_ENG` **`617 B` WASM** compiled by `RS12_MOD` + `PR12_UI`, replacing `783 KB` static WASM), `/app/qr/` (`QR12_UI` `4,892 B`, replacing `9.3 MB` static assets), and `/app/media/` (`VD12_UI` `4,582 B`) are all served directly from `k12_cold.k12f` (`<= 12,288 B` each, zero external static app files)
- **Pure-Grid Playable Chess (`v1.1.0`, `CH12_ENG` + `CH12_UI`):** 19-function chess engine & recursive alpha-beta AI compiled purely by `RS12_MOD` to **`3,522 B` `wasm32`** (zero `rustc`, zero `chess.min.js`) and served directly from `k12_cold.k12f` at https://k12.beto.group/app/chess/ (`20` opening moves + tactical hanging-queen capture verified in Node V8)
- **`CT12` Open Cell Marketplace (`v1.0.0`):** curated 4-cell starter gallery (`MY12`, `UNIT12`, `STAT12`, `TAG12`) exposed via `GET /api/cartridge/gallery` and playable in https://k12.beto.group/app/ (`Cells (CT12)` tab) with offline validation, `CacheStorage` install, `.k12c.json` SHA-256 export, and reset.
- **Mobile Release Status (`v1.0.0`):** native mobile builds are withheld from public GitHub Releases for now; `v1.0.0` publicly ships desktop CLI (`linux-x86_64`, `macos-arm64`), `k12_cold.k12f`, `k12_vm.wasm`, MCP server, browser WASM sandbox, and Paper v3.0.
- **`HHJ12` + `HHJ12_W`:** non-banning adaptive honeypot, decoy `/.env` honeytokens, and sector-targeted verifiable micro-work handshake (`4` campaigns)

## Quickstart (Prebuilt Binaries — Zero `rustc` Required)
Download the matching binary + `k12_cold.k12f` from [GitHub Releases](https://github.com/beto-group/k12-cellware/releases/latest) (built automatically by [release.yml](.github/workflows/release.yml) on every tag):

```bash
# macOS (arm64)
curl -fsSLO https://github.com/beto-group/k12-cellware/releases/latest/download/k12-cellware-macos-arm64
curl -fsSLO https://github.com/beto-group/k12-cellware/releases/latest/download/k12_cold.k12f
chmod +x k12-cellware-macos-arm64 && ./k12-cellware-macos-arm64 --verify-all ./k12_cold.k12f

# Linux (x86_64)
curl -fsSLO https://github.com/beto-group/k12-cellware/releases/latest/download/k12-cellware-linux-x86_64
curl -fsSLO https://raw.githubusercontent.com/beto-group/k12-cellware/main/k12_cold.k12f
chmod +x k12-cellware-linux-x86_64 && ./k12-cellware-linux-x86_64 --verify-all ./k12_cold.k12f

# Linux (arm64 / Raspberry Pi 4 & 5 / Orange Pi / ARM Servers)
curl -fsSLO https://github.com/beto-group/k12-cellware/releases/latest/download/k12-cellware-linux-arm64
curl -fsSLO https://raw.githubusercontent.com/beto-group/k12-cellware/main/k12_cold.k12f
chmod +x k12-cellware-linux-arm64 && ./k12-cellware-linux-arm64 --verify-all ./k12_cold.k12f
```

## 1-Command MCP Setup (Claude Code, Cursor, Codex, Antigravity)
- **Claude Code:**
  ```bash
  claude mcp add k12-cellware -- /path/to/k12-cellware-macos-arm64 --mcp /path/to/k12_cold.k12f
  ```
- **Codex:**
  ```bash
  codex mcp add k12-cellware -- /path/to/k12-cellware-macos-arm64 --mcp /path/to/k12_cold.k12f
  ```
- **Cursor / Antigravity (`mcp.json`):**
  ```json
  {
    "mcpServers": {
      "k12-cellware": {
        "command": "/path/to/k12-cellware-macos-arm64",
        "args": ["--mcp", "/path/to/k12_cold.k12f"]
      }
    }
  }
  ```

## Build From Source (Bare `rustc`, Zero Cargo)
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
- `LM12` is a compact, deterministic, grounded word-transition generator tuned for on-device zero-VPS recall and abstention — it is **not** a frontier general-purpose LLM replacement.
- `k12_pure --serve` enables direct-IP local browsing only when run on `localhost`/`127.0.0.1`; the public sandbox at https://k12.beto.group/app/ runs strictly in browser WASM (including `S-Expr VM`, `Ask K12`, and `Cells (CT12)`).
- **Mobile Apps Deferred Publicly:** Android APK and iOS IPA builds are **not** publicly released in `v1.0.0` yet; releases ship **desktop CLI + WASM sandbox + MCP + Paper v3.0** only.

## License, Terms & Trademark Notice
See [LICENSE.md](LICENSE.md) and `BETO GROUP LLC (d/b/a BETO.GROUP)` Terms v8 at https://k12.beto.group/terms (`PolyForm-Noncommercial-1.0.0` principles + `ELv2` anti-hosted-service & notice-integrity rules + `W3C TDMRep`, `TDM-Reservation: 1`). Individuals have full noncommercial freedom; commercial, corporate, hosted-service, or government use requires a license from `legal@beto.group`. `BETO.888` Core Releases remain separately licensed under MIT at https://www.beto.group/tos. Privacy Policy: https://www.beto.group/privacy.

*K12 Cellware is an independent BETO GROUP LLC project.*
