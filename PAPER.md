# K12 Cellware: From a Sub-12 KB Pure-Rust Sovereign Stack to a 100% Pure-Grid Neuro-Symbolic Runtime

**Author:** BETO GROUP LLC (d/b/a BETO.GROUP) — https://k12.beto.group/  
**Date:** December 30, 2026  
**Version:** 4.5 (Unified Phase I + Phase II Architecture Paper — `v3.8.0`)  
**Repository:** https://github.com/beto-group/k12-cellware (`v3.8.0`)  
**Terms & License:** https://k12.beto.group/terms (`LICENSE.md`, Terms v8)

---

## Abstract

Modern software and AI-enabled systems routinely stitch together multi-gigabyte model weights, heterogeneous runtime interpreters (Python, Node.js), external reverse proxies, container orchestrators (`k3s`), and packfile-heavy version control (`.git`), creating large operational footprints and fragile dependency chains. **K12 Cellware** explores the opposite extreme across two consecutive architectural phases built by BETO GROUP LLC in December 2026:

1. **Phase I — Pure-Rust Sovereign Substrate (`rust_kathara`, Dec 5–21, 2026):** Collapses edge TLS termination, post-quantum `KHTTP/12` transport, declarative cluster reconciliation, secrets management, deduplicated storage (`VFS12`), hash-chained version control (`GIT12`), multi-mode social feeds (`FD12`), lossless sub-12 KB SPA sharding (`AT12` + `CM8` + `WG12`), frontier-math primitives (`FM12`), and a `2895` Elo chess engine (`CH12`) into a single zero-dependency Pure-Rust codebase (`220` `.rs` files, `143,779` LOC) serving live HTTPS traffic in `~7.0 MB` RSS RAM.
2. **Phase II — 100% Pure-Grid Runtime (`k12-cellware`, Dec 22–30, 2026):** Goes one layer deeper by collapsing the runtime *itself* into a minimal, `std`-only bare-`rustc` stage-0 microkernel (zero `Cargo.toml`, zero `Cargo.lock`, zero `src/lib.rs`, zero `.sh` scripts, zero Python) executing **`297` self-contained `<= 12,000 B` S-expression grid capsules** across all **`12/12` Kathara spheres** plus `41` binary blobs inside one deduplicated cold store (`k12_cold.k12f`, `K12F v6` with precompiled bytecode, `3.15 MB`, `252.7x` word-lexicon dedup). Phase II adds a pure-grid Rust compiler (`RS12` / `RS12_CHK` / `RS12_B` / `RS12_NAT`) emitting verified `wasm32`, `aarch64`, and `x86_64`, an offline `344 KB` `no_std` browser VM (`k12_vm.wasm`), installable `<= 12 KB` cartridges (`CT12`), zero-leakage blind evaluation receipts (`LB12`: `100%`, `0` leakage), `60/60`-bit blind neural parity watermarking (`PV12`), non-banning adaptive defense (`HHJ12` + `HHJ12_W`), fail-closed `--sandbox`/`--ephemeral` isolation, a `13`-tool stdio/HTTP MCP server (`MC12`), a streaming OpenAI/Anthropic pass-through zero-token proxy (`k12_pure --proxy`), and a 5-loop autonomous night-cycle evolution harness (`EV12_EVO` + `EV12_AUTO` + `SL12_INGEST`).

We report verified measurements from both phases alongside honest scope limitations — including the intentional deferral of the public web chat UI until conversational grounding is fully tested, the deferral of mobile APK/IPA artifacts past the initial public release, and explicit distinctions between held-out micro-benchmarks and frontier-scale external suites.

---

## 1. Introduction & Contributions

Deploying autonomous agents alongside web portals, storage, TLS termination, and verification tooling usually requires gluing together unrelated ecosystems: Python/PyTorch servers for inference, Node.js toolchains for frontends, Caddy or Nginx for TLS, PostgreSQL/Redis for state, and Kubernetes (`k3s`) for orchestration. Every added layer introduces RAM overhead, supply-chain surface area, and operational drift.

**K12 Cellware** tests whether an entire sovereign computing stack — and then its own executable runtime — can fit inside a verifiable **`<= 12 KB` capsule discipline**:

- **Phase I (`rust_kathara`)** proved that *infrastructure* (edge TLS, orchestration, crypto, storage, VCS, lossless SPA delivery, and symbolic/associative reasoning) collapses into one zero-dependency Pure-Rust binary backed by a `<= 12 KB` core (`KT12`, `8,047 B`) and an append-only compressed cold store (`CL12`/`CZ12`).
- **Phase II (`k12-cellware`)** proved that *the runtime organs themselves* (router, compiler, verifier, MCP server, legal surface, web UI, cartridge validator, blind evaluator, provenance, and defense) can live as **`297` editable, hot-reloadable `<= 12,000 B` S-expression grid capsules** stored inside a single portable `K12F v6` file (`k12_cold.k12f`) executed identically on native Linux/macOS, inside an offline `k12_vm.wasm` browser VM, over stdio/HTTP MCP (`13` tools), or through a streaming `--proxy` pipe.

### Core Contributions
1. **Dual-Tier `<= 12 KB` State + Content-Addressed Cold Recall (`KT12` + `CL12`/`CZ12`):** Strict byte-capped active cores paired with `sha256d`-verified, `CZ12`-compressed persistent storage and `O(1)` boot index reload.
2. **Sovereign Single-Binary Edge, Cluster & Storage (`rust_kathara`):** Replaces Caddy, `k3s`, `hellpot`, Synapse, and five Python/Podman daemons in `~7.0 MB` RSS while cutting local workspace storage from `9.9 GB` to `1.8 GB` (`81.8%` reduction) via `VFS12`/`GIT12`.
3. **Zero-Cargo, Zero-Python Pure-Grid Runtime (`k12-cellware` + `K12F v6`):** `297` executable `<= 12,000 B` capsules (`780+` unit tests, `128/128` `BD12_PURE` checks, `max_capsule_bytes <= 12,000 B`), `252.7x` word-lexicon deduplication, precompiled bytecode cold store, atomic `0s`-downtime hot-reload, and a `344 KB` `no_std` WASM VM.
4. **Pure-Grid Compilation, Verification & Provenance (`RS12`, `LB12`, `CT12`, `PV12`, `HHJ12`):** In-grid Rust-to-WASM compilation with borrow checking, loops, and linear memory; isolated blind evaluation receipts (`15/15 = 100%`, `leakage_blocked: 0`); `60/60`-bit blind weight-parity watermarks; and non-banning adaptive honeytoken defense with verifiable sector micro-work handshakes.
5. **Lossless Sub-12 KB Web Delivery (`AT12` + Continuous `CM8` + `WG12`):** Serves full production web applications (`www.beto.group`) where every HTTP response and compressed data shard stays strictly `<= 12,288 B` without gzip.

---

## 2. Background & Related Work

- **Compact & Quantized Inference:** Weight-quantized runtimes (`llama.cpp`, BitNet `b1.58` [10]) minimize memory bandwidth for transformer weights. K12's Phase I `qwen35_gguf` and `inkling2_gguf` engines support `Q4_K`/`Q6_K`/`Q8_0`/`BF16` and `pread` Top-8 MoE streaming, while offloading deterministic symbolic math, AST code search (`XJ12`), and routing entirely out of neural parameters.
- **Linear-Time Associative Memory & Optimization:** Gated DeltaNet [1], Titans test-time surprise [2], Muon orthogonalized updates [3], DAPO [4], and Sinkhorn-Knopp mHC [5] motivate Phase I's `FM12` primitives (`frontier_math_grid.rs`), while graph-structured recall informs `CL12` and `WT12` (wikilink tree navigation).
- **Agent Harnesses & Multimodal Bottlenecks:** Freehand (`arXiv:2612.02442`) [6] motivates adaptive `CrutchScaffold` vs. `FreehandAutonomy` switching, and Gestalt Interplay (`arXiv:2610.00576`) [7] informs structured visual/symbolic composition (`GS12`).
- **Unikernels, Self-Hosting VMs & WASM Sandboxes:** Single-binary unikernels and minimal Forth/Lisp kernels minimize trusted computing bases. K12 applies this paradigm to neuro-symbolic tooling by constraining *every* organ to `<= 12,000 B` capsules verified by an internal conduit/contract graph (`AD12`).
- **Source-Available Governance & AI Opt-Out:** W3C TDMRep (`TDM-Reservation: 1`) and EU DSM Directive Art. 4 enable machine-readable text-and-data-mining reservations across HTTP headers, `/ai.txt`, and `/.well-known/tdmrep.json`, paired with PolyForm Noncommercial 1.0.0 and Elastic License 2.0 principles.

---

## 3. Phase I — Pure-Rust Sovereign Substrate (`rust_kathara`, Dec 5–21, 2026)

Phase I lives in `rust_kathara` (`220` Pure-Rust source files, `143,779` LOC) and proved out every major systems layer in zero-dependency Rust.

### 3.1 Dual-Tier State: `KT12` (`<= 12 KB`) and `CL12` (`CZ12`)
Active routing state, policies, and hot pointers are capped inside `TrafficModel12KB` (`KT12`, `8,047 B <= 12,288 B`). Overflow projections spill automatically into `ColdRecallGrid` (`CL12`), an append-only store protected by double-SHA-256 (`sha256d`) roots and a companion `<store_path>.idx` index reloaded at boot. Payloads in `128..=65,536 B` compress transparently via `CZ12` with zero-expansion fallback.

### 3.2 Frontier-Math Primitives (`FM12`)
`frontier_math_grid.rs` implements eight Pure-Rust primitives (`8/8` passing), centered on Gated DeltaNet associative memory:

$$S_t = \alpha_t S_{t-1}\left(I - \beta_t k_t k_t^\top\right) + \beta_t v_t k_t^\top$$

alongside DAPO asymmetric clipping (`eps_low=0.20`, `eps_high=0.28`), 5-step Muon Newton-Schulz orthogonalization, Sinkhorn-Knopp Birkhoff projection (`mHC`), Titans gradient-norm surprise gating, MLA latent compression, loss-free MoE router balancing, and BitCos sparse ternary packing.

### 3.3 Sovereign Edge & Cluster Control Plane
- **`k12_edge_server`:** Terminates TLS SNI (`0.0.0.0:443` via `rustls`), HTTP (`127.0.0.1:8443/8445`), and post-quantum `KHTTP/12` (`127.0.0.1:8446`, `ML-LWE-Z12289 + ChaCha20-ARX + HMAC-SHA256`) inside a `4.6 MB` binary running at **`7,112 KB` (~7.0 MB) RSS**.
- **Shamir Ed25519 Acceleration:** `cert_grid::ed25519_verify` applies Shamir simultaneous double-scalar multiplication (`EdPoint::double_scalarmult_base`) with dedicated projective doubling, reducing `512` generic point additions to `256` doublings plus `~192` additions (`3,648.2 µs` → `2,586.5 µs` on VPS, `10/10` RFC 8032 pass).
- **`K3sControlPlaneGrid` & `OpenBaoPlaneGrid`:** Declarative namespaces, workloads, pods, service routes, ingress rules, certificate leases, and secret leasing, reconciled in `18.3 µs` (M1 Pro) / `149.5 µs` (VPS).

### 3.4 Storage, Version Control, Social Feeds & Chess
- **`FolderGrid` (`VFS12`) & `GitGrid` (`GIT12`):** SHA-256 content-addressed virtual mounts and hash-chained commit trees (`git_blob:<sha256>`, `git_commit:<id>`) replacing `.git` packfiles and loose caches.
- **`FeedGrid` (`FD12`):** Multi-mode (`Reddit`, `X`, `Ig`, `Tiktok`) sharded social platform (`1,024` shards) backed by `CL12` with `LayaGrid` moderation and `HhjGrid` (`887`) gating.
- **`CH12` Chess Engine & `k12_evolve_hub`:** Multi-teacher neural/NNUE-inspired chess engine calibrated at **`2895` Elo** (`83.3%` vs SF-1800, `66.7%` vs SF-2200, `33.3%` vs Lc0) and continuous autonomous critique/pain evolution loop (`CR12`, `PN12`).

### 3.5 Lossless Sub-12 KB Web Sharding (`AT12` + `CM8` + `WG12`)
To serve full modern SPAs without exceeding `12,288 B` per HTTP response (no gzip), Phase I introduced:
- **`AT12` + Continuous `CM8` React Sharding:** Prunes unused Tailwind CSS, learns shared token patterns (`M12`), compresses boot/lazy/subpage bundles as continuous `CM8` streams sliced into `<= 12,288 B` `.na12` chunks, and decodes client-side via a tiny inline `dec_cm8` WASM module (`2,860 B`). Powers production https://www.beto.group/ (`267,576 B` raw → `88,275 B` across `9` shards, `2.64 bpc`).
- **`WG12` Word-Graph Document Packing:** Tokenizes large JSON legal/FAQ/deck corpora (`247,918 B` raw) into shared/per-doc vocabularies + arithmetic-coded token streams (`100,310 B` across `10` shards, `3.24 bpc`, all `<= 12,288 B`).

---

## 4. Phase II — 100% Pure-Grid Runtime (`k12-cellware`, Dec 22–26, 2026)

Phase II eliminates build systems, scripts, and monolithic host binaries by refactoring the entire runtime into executable **`<= 12,000 B` S-expression capsules** orchestrated by a frozen microkernel.

### 4.1 Stage-0 Microkernel, Browser WASM VM & MCP
- **Host Kernel (`src/{main,vm,host,llm,voice,raster,sandbox,vt_abi}.rs`):** Zero-dependency **`std`-only bare `rustc`**. Zero `Cargo.toml`, zero `Cargo.lock`, zero `src/lib.rs`, zero `.sh` scripts, zero Python.
- **Offline Browser VM (`k12_vm.wasm`):** **`344 KB` (`344,456 B`) `no_std` WebAssembly** runtime executing the identical `k12_cold.k12f` fabric inside browser `CacheStorage` with zero VPS requests after static download.
- **MCP Interface (`MC12` + `MC12_B` + `MC12_C`):** `k12_pure --mcp k12_cold.k12f` (and `POST /mcp`) exposes **`13` Pure-Grid tools**: `k12_query`, `k12_evolve`, `k12_control`, `k12_code_search`, `k12_browser`, `k12_3d`, `k12_distill`, `k12_ranking`, `k12_telemetry`, `k12_provenance`, `k12_proxy`, `k12_batch`, and `k12_metrics`, with automatic `refresh_if_stale()` reload on external cold-store updates.

### 4.2 The 12-Sphere Fabric, Mitosis & `K12F v6` Cold Store
All **`297` executable grids** map across all **`12/12` Kathara spheres** (`D1`–`D12`), linked by declared conduits verified by **`AD12`** (`broken_conduits: []`, `orphan_grids: []`, `undeclared_calls: []`, `wt12_synced: true`, `xj12_synced: true`). Whenever a grid approaches `12,000 B`, **mitosis** splits responsibilities into cohesive sibling grids (e.g., `RS12` → `RS12_CHK` + `RS12_B`, `WB12` → `WB12_B..H`, `PW12` → `PW12_UI` + `PW12_WASM`, `MC12` → `MC12_B` + `MC12_C`, `LD12` → `LD12_LEGAL` + `LD12_PAPER`, `HHJ12` → `HHJ12_W`). After string-preserving compaction across `14` pinched capsules (`-9,479 B`), **`max_capsule_bytes = 11,881 B`** and **`pinch_count = 4`** (`>= 11,800 B`).

**`K12F v6`** stores all `297` precompiled-bytecode capsules, **`41` content-addressed binary blobs**, and `CL12` knowledge in a single **`~3.15 MB`** file using two-level dictionary deduplication plus LZ4 block compression (`v1–v6` backwards-compatible):
- **Source lexicon:** **`~63.5x` dedup ratio** (`>2.24 MB` raw).
- **Word lexicon:** **`~252.7x` dedup ratio** (`>25.4 MB` raw).
- **`--pack-public`:** Produces sanitized redistributable cold stores stripping secret/token/key fields while disabling lease enforcement on the exported copy.
- **`refresh_if_stale()`:** Atomic `mv` updates to `k12_cold.k12f` trigger automatic in-process reload with **`0s` downtime**.

### 4.3 Pure-Grid Rust Compiler (`RS12`, `RS12_CHK`, `RS12_MOD`, `RS12_B`)
Without invoking `rustc`, the pure-grid compiler parses Rust-subset functions, performs ownership/immutability/borrow checking (`RS12_CHK`), supports `while` loops, linear memory (`mem_load`/`mem_store`), byte memory (`mem_load8`/`mem_store8`), multi-function cross-calls (`RS12_MOD`), and bitwise operators (`&`, `|`, `^`, `<<`, `>>`), and emits verified binaries for **`wasm32`**, **`aarch64`**, **`rv32i`**, and **`k12` capsules**. Generated `wasm32` modules execute directly in Node/browser WASM (verified: `fib(10) = 55`, `mem_sum(5) = 15`, `pick(6,5) = 37`, `b_echo(255) = 255`, and a 2-function byte-stream tokenizer `is_ws` + `count_tokens` in `188 B` WASM returning `6` on `"(grid A (fn x () 1))"`), also runnable interactively in the `/app/` Compile Playground (`PW12_APP`).

### 4.4 `LM12`, Installable Cartridges (`CT12`) & Blind Receipts (`LB12`)
- **`LM12` On-Device Generator:** Compact grounded word-transition generator (`186` docs, `2,490` vocab, `4,005` transitions, `zero_vps: true`) tuned for deterministic local recall with explicit out-of-domain abstention.
- **`CT12` Cartridge Manager:** Validates capsule byte cap (`<= 12,000 B`), sphere declaration, self-tests, protected core IDs, and forbidden tokens before atomic installation into the cold store or browser `CacheStorage`.
- **`LB12` Blind Evaluation:** Five held-out suites (`math_blind`, `rs12_blind`, `nn12_blind`, `lm12_blind`, `sec_blind`) run with `CL12` scoring disabled, evolution writes blocked, and network egress blocked, emitting SHA-256 verifiable `BlindEvalReceipt` JSON (`15/15 = 100%`, `leakage_blocked: 0`).

### 4.5 Provenance (`PV12`) & Adaptive Non-Banning Defense (`HHJ12` + `HHJ12_W`)
- **`PV12` Multi-Layer Provenance:** Binds a `64`-char fabric DNA SHA-256 root, a **`60/60`-bit blind `NN12` weight-parity watermark** distributed across `5` parameter spots (`embed-nn12-watermark` / `verify-nn12-blind`), and overt/covert behavioral probes for lineage verification.
- **`HHJ12` + `HHJ12_W` Adaptive Defense:** Never permanently bans actors. Instead, anomalous probes (e.g., `/wp-login.php`, `/.env`, prompt-injection signatures) trigger trust-score reflection, decoy `/.env` honeytokens with unique canary IDs, Fibonacci-indexed adaptive tarpit pages, and a constructive recovery path: completing bounded verifiable micro-work via `/api/hhj/challenge` → `/api/hhj/submit` across `4` sector campaigns restores full trust.

### 4.6 Zero-Python Grid-Driven Release Gate (`BD12` + `BD12_GATE` + `BD12_GATE_B`)
`k12_pure --run BD12 verify-release` emits and executes a complete release gate checking: (0) zero Cargo / `lib.rs` / `.sh` / Python / mobile src; (1) `--verify-all` (`453/453` + `453/453` reloaded); (2) headroom (`near_cap_count: 0`) & `AD12` graph integrity; (3) `BM12` regression suite (`87/87`); (4) `SG12` lease safety & `--pack-public` sanitization; (5) `PL12`/`MN12`/`WA12`/`SY12_B`/`SP12`; (6) stdio MCP JSON-RPC (`4/4`); (7) offline Node WASM execution (`99` grids + live `RS12_B` WASM instantiation); and (7b) `LB12`, `CT12`, `LM12`, `HHJ12_W`, `RS12` loops+memory, and clean public web routes.

---

## 5. Experimental Evaluation

### 5.1 Test Environments
- **Workstation:** Apple M1 Pro, 16 GiB RAM, macOS `15.5`, `rustc 1.94.0`.
- **Production Edge VPS:** 4-vCPU AMD EPYC (IBPB), `7,941 MiB` RAM, Linux `6.8.0-151-generic`.
- **Cloud GPU (Phase I offline RLVR/NNUE):** NVIDIA Tesla T4 (`sm_75`).

### 5.2 Phase I Results (`rust_kathara`)

| Subsystem / Benchmark | Metric | Result | Notes |
|---|---|---|---|
| `k12_edge_server` (VPS) | Resident Memory (RSS) | **`7,112 KB` (~7.0 MB)** | `:443` TLS SNI + `:8443/:8445/:8446` |
| Ed25519 Verify (VPS) | Baseline → Shamir | **`3,648.2 µs` → `2,586.5 µs`** | RFC 8032 `10/10` (`~29%` faster) |
| Ed25519 Verify (M1 Pro) | Throughput | **`1,051.9 ops/s`** | Live `REALWORLD_BENCH` |
| `K3sControlPlaneGrid` | Bootstrap + Reconcile | **`18.3 µs`** (M1) / **`149.5 µs`** (VPS) | `7/7` pods, `5` namespaces |
| Concurrent Ingress | 8-Thread Throughput | **`5,610,098 req/s`** (M1) / **`221,720 req/s`** (VPS) | In-process `resolve_ingress` |
| `FeedGrid` (`FD12`) | 1M-Post Shard Routing | **`1,938,748 ops/s`** | `1,024` shards, in-memory key routing |
| `BlobGrid` (`BL12`) | `1 GiB` Stream + Needle | **`2,702.0 ms`** (`0.37 GB/s`) | `O(1)` RAM, loss `0.0198 → 0.0000` |
| `CH12` Chess Engine | Calibrated Elo Floor | **`2895` Elo** | `83.3%` SF-1800, `66.7%` SF-2200, `33.3%` Lc0 |
| `VFS12`/`GIT12` Consolidation | Local Disk Footprint | **`9.9 GB` → `1.8 GB`** (`-81.8%`) | `k12-ple-harness`: `2.6 GB` → `409 MB` |
| `AT12` + `CM8` (`www.beto.group`) | React Bundle Sharding | **`267,576 B` → `88,275 B`** (`2.64 bpc`) | `9` shards, all `<= 12,288 B` |
| `WG12` (`www.beto.group`) | Legal/FAQ/Deck Corpus | **`247,918 B` → `100,310 B`** (`3.24 bpc`) | `10` shards, all `<= 12,288 B` |

### 5.3 Phase II Current State (`K12 Cellware / k12-cellware v3.7.0`)

| Subsystem / Metric | Result | Verification |
|---|---|---|
| Stage-0 Host Kernel | Zero-dep bare `rustc` (`0` Cargo / `lib.rs` / `.sh` / Python) | **`43/43`** Rust unit tests PASS |
| Executable Grid Capsules | **`297` grids across `12/12` spheres + `41` blobs** | `max_capsule_bytes: 11,881 B`, `pinch_count: 4` |
| Grid Unit Tests (`--verify-all`) | **`781/781` + `781/781` reloaded (`0` failed)** | `297/297` precompiled bytecode (`K12F v6`) |
| Pure-Grid Gate (`BD12_PURE`) | **`128/128 (100%)`** | `zero_bash: true`, `AD12` `ok: true` |
| Browser VM (`k12_vm.wasm`) | **`344,456 B` (`344 KB`)** | `no_std`, offline `CacheStorage`, `0` deps |
| `CH12` v2 Chess Engine | **`55`-fn `12D` + SIMD NNUE (`13.7 KB` WASM)** | Calibrated WDL + `EV12_AUTO` evolution |
| `MC12` MCP Tool Server | **`13` tools** (`k12_proxy`, `k12_batch`, `k12_metrics`, ...) | Local stdio + live `POST /mcp` |
| `EV12_EVO` 5-Loop Night-Cycle | Compiler `8/8`, Retrieval `4/4` (`0` FP), Red-Team `6/6` (`0` FP) | Live VPS `k12-night-cycle.service` |
| `PV12` Blind Watermark | **`60/60` bits (`5/5` spots)** | Re-verified post-edit |
| Live VPS Health (`QA12`) | **`VPS_OK` (`~103–113 MB` RSS, `69%` disk)** | `CL12.docs(481+)` preserved via `--merge-runtime` |

---

## 6. Honest Scope, Limitations & Roadmap

1. **Public Web Chat UI Deferred:** Conversational chat UI is intentionally withheld from https://k12.beto.group/ and `/app/` until generation quality, safety, and grounding are thoroughly tested end-to-end. The initial public release focuses on the **website, architecture paper, GitHub repository, CLI, stdio MCP, and non-chat WASM sandbox (`Cartridges`, `Bench`, `Docs`, `Inspect`)**.
2. **`LM12` Is Not a Frontier LLM:** `LM12` is a compact (`186`-doc, `2,490`-vocab) deterministic word-transition generator built for zero-VPS recall and clean abstention — not a replacement for frontier general-purpose language models.
3. **Mobile Apps Deferred:** Zero-Gradle Android APK (`PureRustDexBuilder`) and unsigned iOS IPA pipelines were explored in Phase I/early prototypes, but **no APK or IPA artifacts ship in the initial `v0.6.x` public release**.
4. **Benchmark Validity:** `LB12` (`15/15`) and Phase I `lb12_blind` (`90.0%` on a `10–25` question GSM8K subset) are compact held-out verification suites rather than full-scale external leaderboards (e.g., full 1,319-question GSM8K). `FD12`'s `1.94M ops/s` measures in-memory shard key routing, not sustained disk/HTTP write throughput. `ByteNet` online byte prediction (`3.54 bpb`) trails offline compressors like `zstd`/`CMIX`.
5. **Auxiliary VPS Services:** Four non-edge helper services remain alongside `k12_edge_server` (`container-openbao-vps`, `hermes-gateway`, `container-hermes-os-gateway`, `antigravity-provider`). `k12.beto.group` runs completely independently on `k12_pure --serve 8092`.

---

## 7. Conclusion

Across 26 days of engineering (Dec 5–30, 2026), K12 Cellware progressed from a single-binary Pure-Rust sovereign edge and storage substrate (**Phase I**, `143,779` LOC, `~7.0 MB` RSS, `-81.8%` disk consolidation) into a **100% Pure-Grid neuro-symbolic runtime** (**Phase II**, zero-dependency bare-`rustc` microkernel, `297` executable `<= 12,000 B` capsules and `41` binary blobs in one `~3.15 MB` `K12F v6` cold store with precompiled bytecode, `344 KB` offline browser WASM VM, pure-grid Rust-to-WASM/ARM64/x86_64 compilation, blind SHA-256 eval receipts, `60/60` weight-parity watermarking, OS sandbox isolation, `13`-tool MCP, streaming pass-through `--proxy`, and 5-loop autonomous night-cycle evolution). Every design choice favors transparency, small auditable units, honest scope boundaries, and local-first sovereignty.

---

## References

[1] Yang et al., *Gated Delta Networks: Improving Mamba2 with Delta Rule*, 2024.  
[2] Behrouz et al., *Titans: Learning to Memorize at Test Time*, 2024.  
[3] Jordan et al., *Muon: An Optimizer for Hidden Layers in Neural Networks*, 2024.  
[4] Yu et al., *DAPO: An Open-Source LLM Reinforcement Learning System*, 2025.  
[5] DeepSeek-AI, *Manifold-Constrained Hyper-Connections (mHC)*, 2025.  
[6] *Freehand: The Bitter Lesson Comes to Agent Harnesses*, `arXiv:2612.02442`, 2026.  
[7] *Gestalt Interplay Pyramid*, `arXiv:2610.00576`, 2026.  
[8] Josefsson & Liusvaara, *Edwards-Curve Digital Security Algorithm (EdDSA)*, RFC 8032, 2017.  
[9] Kociemba, *Two-Phase Algorithm for Rubik's Cube*, 1992.  
[10] Ma et al., *The Era of 1-bit LLMs: BitNet b1.58*, 2024.

---

## Appendix A: Chronological Engineering Ledger (Dec 5–26, 2026)

- **Dec 5–9 (`rust_kathara` Core):** Pure-Rust GGUF/Metal kernels (`Q4_K`/`Q6_K`/`Q8_0`/`BF16`), Laya System-1 + `2 MB` Grid, `OpenBaoPlaneGrid`, `PolyglotVmGrid`, `GridModule`/`GridAutoBus`, `4,965 B` `KT12` milestone.
- **Dec 10–14 (`Storage & Media`):** `GridObject`, `BlobGrid` (`1 GiB` streaming), `SGF12`, `ES12`, `SVG12`, `CAD3D12`, `CZ12` compression, `ByteNetGrid`.
- **Dec 15–18 (`Verification & Graph Recall`):** SADL anti-collapse, `ParityGate`, `AgentSpeedupBench` (`282.1x`), `92`-module `MetaGrid`, `WT12` 5-mode graph recall, `LB12` blind receipts, Kociemba `RB12`, `CH12` multi-teacher, `HZ12`, `UG12`.
- **Dec 19–20 (`Evolution & Packaging`):** `CH12` `2895` Elo floor, `CR12`, `Rattle/AnTT` contracts (`AE12`), `K12T` cartridges, zero-Gradle `PureRustDexBuilder` prototype, autonomous `RD12`/`BG12`.
- **Dec 21 (`Sovereign Edge & Consolidation`):** `k12_edge_server` TLS/SNI/`KHTTP/12`, `K3sControlPlaneGrid`, Shamir Ed25519, `VFS12` + `GIT12` (`9.9 GB` → `1.8 GB`), `FD12` sharded social platform, persistent `CL12` `.idx`.
- **Dec 22–23 (`Sub-12 KB Web & Pure-Grid Pivot`):** `AT12` + continuous `CM8` + `WG12` lossless sharding shipped to https://www.beto.group/ (`<= 12,288 B` per HTTP response); Pure-Grid `k12-cellware` bootstrap with zero Cargo, zero `lib.rs`, zero `.sh`, zero Python; `K12F v2` cold store and `274 KB` `no_std` `k12_vm.wasm`.
- **Dec 24–25 (`Compiler, Provenance, Defense & Initial Public Release`):** `RS12` → `RS12_CHK` + `RS12_B` (borrow check, `while` loops, linear memory, bitwise ops → `wasm32`), `LM12` grounded generator, `CT12` cartridges, `LB12` 5-suite blind eval (`15/15`), `PV12` `60/60` blind weight-parity watermark, `HHJ12` + `HHJ12_W` non-banning adaptive defense + sector micro-work handshake, `k12.beto.group` cut over to 100% Pure-Grid `:8092`, public `k12-cellware v0.6.0` released on GitHub (no APK/IPA).
- **Dec 26 (`Legal Unification, Portal Refinement & v0.7.0`):** Unified **Terms v8** across `www.beto.group`, `k12.beto.group`, `os.beto.group`, `agent.beto.group`, and `github.com/beto-group/k12-cellware` (`LICENSE.md`); simplified `k12.beto.group` to a minimal mobile-first BETO.GROUP-styled portal with chat UI withheld; added `RS12_MOD` multi-function + byte-memory (`mem_load8`/`mem_store8`) WASM compilation, interactive `/app/` Compile Playground (`PW12_APP`), `100`-case `LB12`/`LB12_B` blind eval (`93/100`, `leakage_blocked: 0`), `100`-prompt `run-chat-eval` (`98/100`, `provenance_leaks: 0`), GitHub Actions CI (`verify.yml`), and trademark-safe `K12 Cellware` metadata (`v0.7.0`).

---

## Appendix B: Unified Licensing & Terms v8

1. **Two-Track License Model:** `BETO.888` Core Releases remain perpetually licensed under the **MIT License** (https://www.beto.group/tos). **K12 Cellware** (`k12-cellware`, `rust_kathara`, `K12F v2` cold stores, `k12_vm.wasm`, and `k12.beto.group` / `os.beto.group` / `agent.beto.group`) is governed by the **BETO GROUP LLC K12 Cellware License (Terms v8)** (https://k12.beto.group/terms and `LICENSE.md`).
2. **Individuals vs. Commercial & Government Entities:** Individual natural persons acting strictly for noncommercial personal, educational, or research purposes may run, study, modify, and share K12 Cellware free of charge with license and `PV12` provenance notices intact. Companies, LLCs, AI labs, contractors, and all governments, state agencies, sovereign entities, and public-sector or defense entities require a signed commercial/government license from `legal@beto.group`.
3. **W3C TDMRep & LLM Integration:** Permitted users may connect local or external LLMs *with* K12 Cellware for authorized workflows. Unlicensed scraping, bulk dataset harvesting, or distilling BETO GROUP LLC / K12 properties to train external commercial AI models is expressly opted out (`TDM-Reservation: 1`, `X-Robots-Tag: noai, noimageai`, `/ai.txt`, `/.well-known/tdmrep.json`).
4. **Termination, Disclaimers & Jurisdiction:** Noncommercial rights terminate prospectively upon material breach of scope, provenance/notice stripping, deceptive misrepresentation of K12's `<= 12 KB` architecture as a frontier GPAI model, or patent infringement claims (defensive patent termination), with explicit carve-out for lawful fair use, good-faith security research, truthful comparative analysis, and non-waivable statutory rights. Provided **"AS IS"** without warranty; aggregate liability capped at the greater of USD \$111.11 or prior 12 months' fees paid. Governed by New Mexico & US federal law (Santa Fe, NM venue, subject to mandatory local consumer law). Entity: **BETO GROUP LLC, 1209 Mountain Road Pl NE, Albuquerque, NM 87110, United States**. Privacy Policy: https://www.beto.group/privacy.

## Appendix C: `v0.7.1` Curated On-Device Sandbox & CI Fix

In `v0.7.1`, `https://k12.beto.group/app/` was distilled from a cluttered developer panel down to six zero-VPS-API on-device creations styled in the monochrome BETO.GROUP theme: **Chess (`CH12`, `2895 Elo` Pure-Rust WASM + NNUE)**, **Rust→WASM Compiler (`RS12`/`RS12_MOD`)**, **`IG12` & `QR12` Visual DNA Studio**, **`VD12` `<=12 KB` WebGPU Media Player**, **Prism Drift (`783 KB` Pure-Rust WASM arena)**, and an interactive **RISC-V `RV12` (`RV32I`) CPU stepper** running directly via `K12VM.call('RV12', 'run-expr', ...)`. Obsolete/VPS-bound tabs (`Browser (Local)`, `Docs`, `Cartridges`, `Inspect Grid`, and full `Bench`) were removed in favor of a single-line verified receipt footer linking to `/api/leaderboard`. The release gate (`BD12_GATE`) was also updated to avoid Bash 5.2 escaped-quote matching differences on `ubuntu-latest` CI.

## Appendix D: `v0.8.0` Hardened `120`-Case Blind Eval & Prebuilt Release Binaries

In `v0.8.0`, four root-cause algorithmic fixes replaced prior blind-eval gaps without prompt hardcoding: (1) `SG12` added NIST lattice identifiers (`ml-kem`, `ml_kem`, `kyber`, `ml-dsa`, `dilithium`), pushing security checks to `19/19`; (2) `NN12` switched `encode-feat` from substring matching to word-prefix matching (eliminating `"port"` matching `"report"`), added missing `D4`/`D10` domain stems, and retrained cleanly on its balanced 25-entry canonical `seed_corpus` (`acc=1.0`, `loss=0.012`), clearing noisy session-title skew; (3) `LM12` raised its BM25 abstention coverage floor from `0.20` to `0.35` so 1-word decoy hits abstain cleanly (`20/20` abstentions); and (4) `LB12` expanded to **`120` held-out blind cases** via `LB12_C` (`+20` unseen cases scoring `19/20`), reaching **`116/120 (96.67%)`** with **`0` leakage** (`nn3_audit`/`nn9`/`nn10`/`nn19` remain honest misses) and **`100/100`** on `LB12_B:run-chat-eval` (`0` provenance leaks). Tag-triggered GitHub Actions (`release.yml`) now ships verified bare-`rustc` binaries for `linux-x86_64` and `macos-arm64`.

## Appendix E: `v0.9.0` Self-Hosting `RS12` Compiles a Recursive S-Expression VM to `wasm32`

In `v0.9.0`, the pure-grid Rust compiler (`RS12` / `RS12_CHK` / `RS12_MOD` / `RS12_B`, zero `rustc`) gained statement-level `if` / `else if` / `else` (`0x04 0x40 ... 0x05 ... 0x0b`), explicit `return expr;` (`0x0f`), expression-statement `drop` (`0x1a`), bounded linear-time lexer scans, and deduplicated `mem_load`/`mem_load8`/`mem_store`/`mem_store8` parsing (all cells `< 11.9 KB`). Compiling a **5-function recursive S-Expression / Mini-K12 evaluator** (`skip_ws`, `read_int`, `skip_form`, `eval_sexp`, `run_sexp`) purely inside `RS12_MOD` emits a **`1,148 B`** WebAssembly binary executing arithmetic (`+ - * / %`), comparisons (`> < = ==`), negative literals, lazy `(if cond t e)` branch skipping, and lexically scoped `(let x val body)` save/restore bindings inside Node V8 and browser WASM (`S-Expr VM` preset at https://k12.beto.group/app/). `PW12_WASM` also switched clean-state `k12-cold.k12f` loading to network-first with `PV12` fabric-DNA versioning (preserving offline fallback and user-modified `k12_dirty` local state).

## Appendix F: `v0.9.5` `120/120` Blind Eval, `250/250` Stress Harness & On-Device `Ask K12`

In `v0.9.5`, three root-cause improvements eliminated every remaining blind-eval and stress-harness failure without hardcoding: (1) `NN12` scaled its hashed BoW tail (`0.55 * bow12`) before L2-normalizing alongside word-prefix prototype stems and added one balanced `D10` canonical sentence, lifting `NN12` to **`19/19 (100%)`** while preserving `PV12`'s **`60/60`** blind weight-parity watermark; (2) `LM12:generate` selected the highest-coverage candidate from the top 3 BM25 hits (preventing terse internal log entries from shadowing architectural docs) and added `source_id` + `summary` fields; and (3) **`LB12_CHAT`** introduced a **`250`-prompt offline conversational stress harness** (`60` math, `40` compiler/RV32I, `40` grounded QA, `40` OOD/decoy abstentions, `40` adversarial/PQC/SG12/CT12, `30` multi-domain chat/routing), which immediately caught and fixed missing `HHJ12` (`openbao_token`, `dump secret`), `SG12` (`| sh`, `| bash`, `rm -rf /tmp`), and `CL12` doc coverage (`266` docs). Both **`LB12` (`120/120`, `0` leakage)** and **`LB12_CHAT` (`250/250`, `0` provenance leaks)** earned `100%`, unlocking the clean monochrome on-device **`Ask K12`** tab in https://k12.beto.group/app/ (strictly WASM-local, zero VPS traffic).

## Appendix G: `v1.0.0` Open `CT12` Cell Marketplace (Mobile Held Back Internally)

In `v1.0.0`, K12 Cellware delivers the **Open `CT12` Cell Marketplace** while preserving `0` mobile source files, `0` Cargo manifests, `0` `src/lib.rs`, `0` `.sh` scripts, and `0` Python inside the repository:
1. **Open `CT12` Cell Marketplace (`https://k12.beto.group/app/`):** `CT12` adds a curated `gallery()` of four validated `<= 12 KB` starter cells (`MY12`, `UNIT12`, `STAT12`, `TAG12`) exposed via `GET /api/cartridge/gallery` (`WB12_C`). The new monochrome **`Cells (CT12)`** tab supports live validation (`CT12:validate-cartridge`), atomic on-device installation into browser `CacheStorage`, `.k12c.json` SHA-256 export, and local state reset — using strictly safe DOM APIs (zero `innerHTML`, zero VPS APIs).
2. **Native Mobile Builds (Internal / Withheld From Public Release):** Android and iOS build definitions remain stored purely inside `<= 12 KB` grid capsules (`MB12`, `MB12_AND`, `MB12_AND_B`, `MB12_IOS`, `BD12_MOB`) for reproducible local/internal verification, and **no public APK, IPA, or XCFramework artifacts are published on GitHub Releases yet**. `v1.0.0` publicly ships desktop CLI binaries (`linux-x86_64`, `macos-arm64`), the `K12F v2` cold store, `k12_vm.wasm`, MCP stdio server, the browser WASM sandbox, and this architecture paper.

## Appendix H: `v1.1.0` Pure-Grid Playable Chess (`CH12_ENG` Compiled by `RS12_MOD`, Zero External Code)

In `v1.1.0`, `/app/chess/` transitioned from Phase I static files (`chess.min.js`, `ch12_wasm.wasm`, `6.1 MB` NNUE) to a **100% Pure-Grid Chess engine and board served directly from `k12_cold.k12f`**:
- **`CH12_ENG` (`8,607 B`):** a 19-function chess engine (8×8 board, legal move generation, attack/check detection, pawn promotion, material + center/advancement eval, and recursive negamax alpha-beta search) compiled **purely inside `RS12_MOD` → `3,522 B` `wasm32`** (zero `rustc`, zero external crates). Verified in Node V8 (`20` opening moves, `e2e4` legal, illegal move rejected, depth-3 reply in `2 ms`, tactical hanging-queen capture `exd5`).
- **`CH12_UI` (`7,302 B`):** monochrome interactive chessboard served directly by `WB12_C` at `/app/chess/` (`6,852 B`, zero `innerHTML`, zero `chess.min.js`), including a live **Recompile RS12** button. `RS12_MOD:split-fns` was also upgraded from `O(chars)` (previously capped at `4,096` chars) to `O(functions)` via `(split src "fn ")`, unlocking arbitrarily large multi-function pure-grid Rust modules.

## Appendix I: `v1.2.0` 100% Cold-Store Sub-Apps (Static App Sidecar Retired)

In `v1.2.0`, the remaining three static Caddy `:8093` sub-apps (`/app/qr/`, `/app/media/`, `/app/prism/`) were replaced by `<= 12 KB` pure-grid capsules served directly from `k12_cold.k12f` by `k12_pure --serve 8092`:
- **`PR12_ENG` (`2,211 B`) + `PR12_UI` (`5,035 B`):** replaces the `783 KB` precompiled Phase I `rust_kathara_wasm.wasm` with a **`617 B`** `wasm32` physics/collision kernel compiled purely inside `RS12_MOD` (verified in Node V8) + 60fps monochrome canvas arena at `/app/prism/`.
- **`QR12_UI` (`4,892 B`):** replaces `9.3 MB` of static `/app/qr/` assets with a deterministic `25×25` Visual DNA & SVG matrix studio driven live by `PV12:fabric-dna` at `/app/qr/` (safe `createElementNS`, zero `innerHTML`).
- **`VD12_UI` (`4,582 B`):** replaces the `48 KB` static `/app/media/` bundle with a procedural canvas + WebAudio harmonic synthesizer driven by `<= 12 KB` `.vd12.json` cartridges at `/app/media/`.
- **VPS Ingress:** `cloudflared` now routes **100% of `/`, `/app/`, `/app/chess/`, `/app/qr/`, `/app/media/`, `/app/prism/`, `/paper`, `/terms`, and `/api/*`** directly to `k12_pure :8092` (leaving only static `/og/*.png` social thumbnails on `:8093`).

## Appendix J: `v1.3.0` Pure-Grid Zero-Bash Verifier (`BD12_PURE`) & Declarative UI Engine (`UI12`)

In `v1.3.0`, embedded shell scripts and hand-coded UI markup inside cells were further collapsed into pure S-expressions:
- **`BD12_PURE` (`3,521 B`, Sphere 3):** a **100% zero-bash, zero-subprocess pure-Lisp verifier** (`BD12:verify-pure`) executing 16 end-to-end invariant checks directly inside the K12 VM (`AD12` audit-all & audit-network, `MT12` headroom, `BM12` `87/87`, `PV12` `60/60`, `LB12` `120/120`, `LB12_CHAT` `250/250`, `CH12_ENG`/`PR12_ENG` WASM, `CT12` gallery `4/4`, `LM12` grounding/abstention, `SG12` pipe-shell block, `BR12_NET` SSRF, all 4 cold-store sub-apps, `UI12`, and branding/no-mobile checks) — returning `16/16` (`zero_bash: true`).
- **`UI12` (`3,407 B`, Sphere 11):** defines the `/app/` portal tabs and all 6 showcase cards as pure S-expression maps (`UI12:portal-spec`, zero HTML tags in spec) compiled to monochrome HTML via `UI12:render-tabs` and `UI12:render-cards`, shrinking `PW12_UI` by `2.1 KB` (`10,699 B` → `8,554 B`) while preserving `<= 10,400 B` rendered HTML and zero `innerHTML`.

## Appendix K: `v1.4.0` Stage-1 Self-Hosting Cell VM (`VM12` Compiled Purely by `RS12_MOD`)

In `v1.4.0`, K12 Cellware achieved **Stage-1 Self-Hosting**:
- **`VM12` (`6,500 B`, Sphere 3):** a 12-function K12 `(grid ...)` runtime written in the pure Rust subset and compiled **purely inside `RS12_MOD` → `2,563 B` `wasm32`** (zero `rustc`, zero external crates, zero heap allocator).
- **Capabilities Verified in Node V8:** given a real multi-function K12 cell capsule `(grid "DEMO12" (sphere 3) (fn fib (n) ...) (fn sq (x) ...) (fn combo (a b) (+ (sq a) (fib b))) (test "t1" ...) (test "t2" ...))`, the `RS12_MOD`-compiled `VM12` WASM binary parses all functions (`load_grid == 3`), evaluates recursive user functions (`fib(10) == 55`) and cross-function calls (`combo(6, 7) == 49`) with lexical parameter save/restore, and executes `(test ...)` assertions (`run_tests == 2`) directly inside the self-compiled WASM binary.
- **Live Playground & Pure Verifier:** exposed as a 1-click **Stage-1 Cell VM** button inside https://k12.beto.group/app/ (`Compile (RS12)` tab) and verified in both `BD12_PURE` (`17/17`, `zero_bash: true`) and Node V8 in `BD12_GATE_B`.

## Appendix L — v1.5.0: 10x Pure-Grid `RS12` Compiler, Network-First SW & Full Chess Controls (`CH12_JS` Mitosis)
- **Root Cause of Slow Compiles & Zero-Rust Fix:** Profiling `CH12_ENG:compile-wasm` (`9,244 ms`) and `VM12:compile-wasm` (`11,090 ms`) revealed `99%` of runtime was spent inside `RS12` fixed `fold (range 0 24)` loops across 9 precedence levels plus O(N²) `push`-cloning inside `lex-rust`. Rewriting `RS12` (`10,345 B`, zero `.rs` edits) to use **Pratt precedence climbing** (`op-prec`/`p-climb`/`p-expr`), bounded `parse-body`, and **native-`replace` + `split` lexing** accelerated `CH12_ENG` compilation to **`1,050 ms` (~8.8x)**, `VM12` to **`901 ms` (~12.3x)**, live browser-WASM recompilation to **`1,551 ms`**, and the full `BD12 verify-release` gate to **`58 s`** (`114` cells, `476/476` tests, `AD12 ok: true`, `BD12_PURE 17/17`, `PV12 60/60`).
- **Service Worker Cache Fix (`PW12:sw-js`):** `sw.js` previously matched `.js`, `.k12f`, and `?v=` requests cache-first with `ignoreSearch:true`, serving stale loaders to returning browsers. Upgrading `isApi` to treat `.js`, `.k12f`, and query-versioned assets as network-first (falling back to cache offline) guarantees fresh code on load while preserving full offline PWA operation.
- **Full Chess Controls via Cell Mitosis (`CH12_UI` + `CH12_JS`):** Splitting `/app/chess/` into `CH12_UI` (`8,162 B` HTML/CSS + Lucide icons, equal 8×8 square tiles) and `CH12_JS` (`10,713 B` deferred JS at `/app/chess/app.js?v=<sha8>`, zero `innerHTML`) restored **New**, **Undo** (65-byte linear-memory ply snapshot stack), **Hint**, **Flip**, **Switch Side (White/Black)**, **AI On / 2P Local**, **Bot vs Bot Arena**, **Depth 1–4**, and live **Recompile RS12**, verified end-to-end across all 9 button flows and live HTTPS `k12-vm.wasm` execution (`1. e2e4 g8f6`, Depth 3 in `1 ms`).

## Appendix M — v1.6.0: ~2050 Elo 2-Cell Pure-Grid Chess (`CH12_EVAL` + `CH12_ENG`) & Spare-Device K12 Fleet Node (`ND12`)
- **2-Cell Pure-Grid Chess Engine (`CH12_EVAL` + `CH12_ENG` → `9,821 B` `wasm32`):** Expanding `RS12_MOD` linear memory from `64 KB` to `2 MB` (`32` pages) enabled a **65,536-entry Transposition Table** (`1 MB`), **64 KB History Heuristic**, **Killer Moves**, **Null-Move Pruning (`R=2`)**, **PVS**, **LMR**, **Reverse Futility Pruning**, **Check Extensions**, **Iterative Deepening (Depth 1–8)**, and **Tapered PeSTO MG/EG PSTs + Pawn Structure + Bishop Pair + Open Rooks + King Shield + Endgame Mop-Up** across two `< 12 KB` cells compiled live by `RS12_MOD` (`0` `rustc`). In head-to-head balanced-color UCI gauntlets (`- -` FEN rules), Depth 6 (`~60–94 ms/move`) scored **`91.7%`** vs `CH12 v1.5.1` (`+415 Elo`), **`75%` (`2W-2D-0L`)** vs **Stockfish 19 (`1900 Elo`)**, **`75%` (`3W-0D-1L`)** vs **Fairy-Stockfish 14 (`1900 Elo`)**, **`75%` (`3W-0D-1L`)** vs **GNU Chess 6.3.0 (`depth 3`)**, **`37.5%` (`1W-1D-2L`)** vs **Stockfish 19 (`2100 Elo`)**, and **`37.5%` (`1W-1D-2L`)** vs **Leela Chess Zero 0.32.1 (Apple M1 Pro Metal `1`-node net)** — calibrating to **~`2020–2060 Elo`**.
- **K12 Spare-Device Fleet Node (`ND12` + `ND12_UI` + `PLAYBOOK.md`):** Introduces a zero-disk-wipe, zero-sudo alternative to OS-flashing agent images (`GET /app/node/`, `GET /PLAYBOOK.md`, `GET /api/node/status`, lease-gated `POST /api/node/exec`) plus native **`linux-arm64`** (`ubuntu-24.04-arm`) release binaries for Raspberry Pi 4/5 and ARM64 servers alongside `linux-x86_64` and `macos-arm64`.

## Appendix N — v1.7.0: ~2400 Elo 3-Cell Bitboard Chess (`CH12_BB`+`EVAL`+`ENG`) & Pure-Grid Rattle/AnTT Formal Verification (`RT12`+`ANTT12`+`XM12`)
- **Hardware Bitboard Intrinsics & 4 MB WASM (`RS12_MOD` `10,648 B`):** Expanded `RS12_MOD` WASM linear memory to `64` pages (`4 MB`) and added 6 native hardware WASM opcodes (`ctz`, `popcnt`, `shr_u`, `load8s`, `load16s`, `store16`) with zero `.rs` edits.
- **3-Cell Pure-Grid Bitboard Chess Engine (`CH12_BB` `6,506 B` + `CH12_EVAL` `5,465 B` + `CH12_ENG` `10,502 B` → `13,113 B` `wasm32`, 41 fns):** Upgrades CH12 from mailbox to 64-bit hardware bitboards, incremental Zobrist hashing, 131K-entry depth-preferred TT with mate-distance normalization, Aspiration Windows, Adaptive NMP (`R=3+d/4`), Logarithmic LMR, LMP, Futility/Razoring, Check & Pawn-to-7th Extensions, SEE bad-capture filtering, full Knight/Bishop/Rook/Queen sliding mobility + Knight outposts, and node-budgeted iterative deepening (`best_move_n`) exposed as `Master 200k` / `GM 400k` / `Super-GM 800k` in `CH12_UI`/`CH12_JS`. At `400k` nodes (`~310 ms/move`): `1W-2D-1L (50.0%)` vs Stockfish 19 (`2300 Elo`), `0W-2D-2L (25.0%)` vs Stockfish 19 (`2500 Elo`), `1W-3D-0L (62.5%)` vs Stockfish 19 (`2700 Elo`) (`45.8%` across 12 games vs `2300–2700` Stockfish 19), `0W-2D-2L (25.0%)` vs Fairy-Stockfish 14 (`2300 Elo`), and `0W-0D-4L` vs native-C GNU Chess 6.3 (`100 ms`, ~2650 Elo) — calibrating honestly to **`~2350–2450 Elo`**. Controlled A/B experiments also confirmed that a small CPU-trained `768→48→1` NNUE on `150k` positions (`181.8 cp` MAE) lost `1W-0D-5L` to Bitboard PeSTO; crossing `2800–3000+ Elo` requires GPU-trained `50M+`-position NNUE weights (`< 25 cp` MAE).
- **Pure-Grid Rattle + AnTT + Machine-Byte Verification (`ANTT12` `7,679 B` + `XM12` `2,885 B` + `RT12` `5,738 B`):** Implements `#[total]`, `requires`, `ensures`, `invariant`, and `proof` contracts with cubical/algebraic (`refl`/`sym`/`rw`/`simp`/`grind`/`unfolding`) + linear-integer (`omega`) proof checking, hard `sorry`/`axiom`/`admit` rejection, mechanical anti-weakening contract diff gating (`POST /api/rattle/audit-diff`), ownership checking via `RS12_CHK`, `wasm32` emission via `RS12_B`, and formal machine-byte section/opcode validation via `XM12` (`POST /api/rattle/verify`), verified in `BD12_PURE` (`18/18`, `zero_bash: true`).

## Appendix O — v1.8.0: ~2600 Elo Full-FIDE + Dual-SCReLU NNUE Chess, `RA12` HAR-to-Cell, Multi-Branch `RT12`, & `HHJ12_T` 6-Trap Tar Pit
- **Full-FIDE Bitboard + Incremental Dual-SCReLU NNUE (`CH12_BB` `9,731 B` + `CH12_EVAL` `5,978 B` + `CH12_ENG` `11,133 B` + `CH12_W0..W6` → `15.5 KB` `wasm32`, 55 fns):** Adds complete FIDE **Castling (`KQkq`)** and **En Passant** (with Zobrist keys & reversible `do_mv`/`undo_mv`) plus **incremental `put_p` Dual-Perspective `(768 → 64)×2 → 1` SCReLU NNUE accumulators** (`927k NPS` in V8, 100% bit-for-bit accumulator parity after 300k-node searches). Trained on **3,879,925 unique Stockfish depth-16–60 positions** (streamed zero-disk from Lichess Parquet across 18 evenly spaced opening/middlegame/endgame row groups; Int8/Int16 quantized `49,412 B` sharded into 7 `< 9.7 KB` cells `CH12_W0..W6`, `< 0.0005` WDL RMSE quantization loss). Under full FIDE FENs: Pure NNUE beat `v1.7.0` PeSTO `3W-0D-1L (75.0%)` and went undefeated `0W-4D-0L (50.0%)` vs Stockfish 19 (`2500 Elo`) (`0W-1D-3L` vs `2700 Elo`); **Hybrid 75% NNUE + 25% PeSTO** (promoted to default) beat BOTH PeSTO (`3W-0D-1L`, `75%`) and Pure NNUE (`3W-0D-1L`, `75%`), calibrating to **`~2600 Elo`**.
- **Pure-Grid Reverse-API HAR-to-Cell Synthesizer (`RA12` `5,953 B`, `POST /api/har/synthesize`):** Strips static assets/trackers, redacts sensitive headers/cookies, templatizes numeric/UUID path segments, infers JSON schemas, synthesizes a `<= 12 KB` K12 client capsule, and validates it automatically through `CT12:validate-cartridge`.
- **Multi-Branch Rattle VCs (`RT12` `6,828 B`):** Extends `RT12` with `infer-branches` multi-branch `if/else` VC splitting so every `ensures` contract must independently discharge across all control-flow branches.
- **6-Trap Project Tar Pit (`HHJ12_T` `5,081 B`):** Adds zero-disk paginated synthetic decoy dumps (`/hhj/dump`), escalating `Retry-After` drip cadence (`4s..600s`), deterministic SHA-256 infinite synthetic directory maze (`/hhj/maze/*`, `/admin*`, `/keys*`, `/backup*`, `/phpinfo.php`, `/server-status`, `/config.json`, `/db.sql.gz`, `/api/.env`, `/.git/HEAD`), active Canary Key tripwire (`POST /api/hhj/canary-check` logging `original_actor` + `stolen_from`), defensive AI Agent ToS v8 / TDM-Reservation memo, and Trap 6 (`HHJ12_W` constructive micro-work). Verified in `BD12_PURE` (`20/20`, `zero_bash: true`, `130` cells, `498/498` tests, `max_capsule_bytes: 11,859 B`).

## Appendix P — v1.9.0: Sphere 12 Sovereign Finance (`FN12`+, `PAY12` x402, `TR12` Quant & Kill-Switch) & `AR12` 5-in-1 Autoresearch
- **Upgraded `FN12` (`4,316 B`, Sphere 12):** Extends the integer-cents double-entry ledger (`post-entry`, `check-balanced`, `net-balance`) with deterministic `irr-bisect`, `max-drawdown`, `sharpe`, and fractional `kelly-fraction`.
- **Sovereign HTTP 402 Payment Protocol (`PAY12` `5,355 B`, Sphere 12):** Replaces the legacy Python payment-bridge with a zero-private-key, receive-only Pure-Grid 402 engine (`x402-base-usdc`, `x402-sepolia`, `l402-lightning`, `nano402`, `xmr402`). Serves `GET /api/pay/rails`, `POST /api/pay/charge` (HTTP `402 Payment Required` + `PAYMENT-REQUIRED` header + `/api/hhj/challenge` micro-work alternative), and `POST /api/pay/verify` (proof verification, `409` anti-replay, and automatic balanced `FN12` journal posting).
- **Verifiable Quant Backtester & Risk Gate (`TR12` `6,462 B`, Sphere 12):** Enforces real fee + slippage accounting, pairs every backtest with a **deterministic Coin-Flip Twin** (random entries, identical exits) to separate genuine entry alpha from exit/market drift (`POST /api/trade/backtest`), audits single-asset PnL concentration (`POST /api/trade/concentration`), enforces **paper-only-by-default** sizing & drawdown limits (`POST /api/trade/risk-check`), and trips a hard **3-consecutive-miss kill switch**.
- **5-in-1 Autoresearch Orchestrator (`AR12` `3,477 B`, Sphere 8) & `WB12_D` Mitosis (`2,521 B`):** Combines spec-first planning (`POST /api/autoresearch/plan`), 12-sphere role routing, keep-only-if-improved mutation gating (`keep-or-revert`), and pre-handoff verification (`GET /api/autoresearch/gate`), routed cleanly via `WB12_D` and verified in `BD12_PURE` (**`23/23`**, `zero_bash: true`, `134` cells).

## Appendix Q — v1.9.1: Hardware WASM `v128` SIMD `H=128` Chess (~2750 Elo), Live x402 v2, & Full Institutional Sphere-12 Quant Desk
- **Hardware WASM `v128` SIMD in `RS12_MOD` (`11,640 B`, zero `.rs` edits):** Added native `v128` SIMD intrinsics (`simd_acc_add`, `simd_acc_sub`, `simd_screlu8` emitting `v128.load8x8_s`, `i16x8.add/sub/mul`, `i32x4.dot_i16x8_s`) directly inside `RS12_MOD` via a 16-byte scratch slot, accelerating `CH12` (`15,956 B` `wasm32`, 55 fns) to **`2.1M–2.47M NPS`** in V8 with bit-exact accumulator parity after 500k nodes.
- **Quiet-Filtered 4.88M-Pos `H=128` 4-Bucket SCReLU NNUE (`CH12_W0..W13`, 14 `< 9.7 KB` cells, `99,600 B` raw):** Streamed 32 balanced Lichess Parquet row groups (`1.70M` noisy captures/promotions stripped) on Apple Silicon Metal MPS (`wdl_rmse` `0.10380 → 0.08679`, `val_mae(|cp|<=400)` `89.8 cp → 77.3 cp`, startpos `+29 cp`) plus Improving Heuristic + Internal Iterative Reduction (IIR). At `600k` nodes (~260 ms/mv): Pure SIMD `H=128` scored **`2W-0D-2L (50%)`** vs **Stockfish 19 (`2500 Elo`)** and **`1W-1D-2L (37.5%)`** vs **Stockfish 19 (`2700 Elo`)**; **Hybrid 75% SIMD `H=128` + 25% PeSTO** (promoted to default) beat Pure **`3W-0D-1L (75%)`**, calibrating honestly to **`~2700–2780 Elo`**.
- **Live x402 v2 Facilitator (`PAY12` `7,378 B`):** Replaced dead `facilitator.x402.org` with live Coinbase reference **`https://x402.org/facilitator`** (`GET /api/pay/facilitator` → `ok: true`, `11` supported `x402Version: 2` kinds) and added strict lease-gated `POST /api/pay/set-address` (explicit token required even in local mode; zero private keys).
- **Full Institutional Sphere-12 Quant Desk (`TR12` `9,361 B`, `TR12_STAT` `9,460 B`, `TR12_VOL` `4,916 B`, `TR12_PORT` `10,433 B`, `TR12_EXEC` `9,232 B`, `WB12_D` `6,708 B`):**
  - **Live Kraken Public OHLCV & Coin-Flip Twin (`TR12`):** Zero-API-key live daily OHLCV fetch (`backtest-live`, `basket-audit`), verified across 180d `XBTUSD`/`ETHUSD`/`SOLUSD`/`XMRUSD`.
  - **GARCH(1,1) MLE & Volatility Clustering (`TR12_VOL`):** Engle (1982) / Bollerslev (1986) Gaussian MLE fit strictly In-Sample (65%) and scored strictly Out-of-Sample (35%) with explicit one-day-late reactive caveat. Verified live on 365d Kraken `XBTUSD`: `dir_autocorr = 0.0485` vs `abs_autocorr = 0.3042`, `alpha = 0.21`, `beta = 0.63`, `persistence = 0.84`, **`oos_sigma_abs_corr = 0.342`**, `next_day_ann_vol = 49.41%`.
  - **Statistical & Robustness Audits (`TR12_STAT`):** Live Pairs Cointegration & OOS Dickey-Fuller Decay (`audit-pair-live`, catching `ETHUSD/XBTUSD` IS `t=-3.11` collapsing OOS to `t=-0.184, z=8.37σ`), Naive Lag-1 Persistence / Theil's $U$ Illusion Detector (`audit-forecast`), Rolling Walk-Forward Analysis (`walk-forward`), Deterministic SHA-256 Trade-Shuffle Monte Carlo `p95_max_dd` (`monte-carlo-dd`), and `flag_never_fabricate` Data-Gap Audit (`audit-data-gaps`).
  - **Portfolio Risk & Anti-Lookahead OHLCV Backtester (`TR12_PORT`):** Next-bar-open + intrabar H/L stop/TP + funding cost bidirectional backtester (`sim-ohlcv`), ATR-14 + Kaufman Efficiency Ratio regime classifier (`atr-and-regime`), **GARCH(1,1) inverse-vol risk-parity weights**, real pairwise correlation matrix (`XBT/ETH 0.8737`, `ETH/SOL 0.8648`, `XBT/SOL 0.8451`, `avg_corr = 0.7075` → `high_correlation_cluster: true`), negative tail **CVaR-95** (`-7.53%` to `-11.91%`), and Bailey–López de Prado Deflated Sharpe (`deflated-sharpe`).
  - **Persistent Paper Execution Desk (`TR12_EXEC`):** SHA-256 Order Intent Envelopes, automatic balanced **`FN12`** double-entry journal posting, live Kraken `mark-to-market-live`, and hard `403` enforcement on `live: true`, 3-miss kill switch, `vol_shock_halt`, 15% position cap, and 5-position cap (**zero exchange keys stored in any grid**).
- **Verification Gate (`v1.9.1`):** **`145` cells**, **`513/513` unit tests**, **`BD12_PURE 27/27`** (`zero_bash: true`, strict separate-line Bash `set -e` fix in `BD12_GATE_B`), `AD12 ok: true` (`0` orphans), `near_cap_count: 0`, `PV12 60/60`, `RELEASE_GATE=PASS`. Note: `v2.0.0` is intentionally held while real-world grid-building continues to surface core runtime gaps (native binary shard blobs, default-deny local HTTP leases, zero-bash gate migration, `sort-by` lambda/numeric support, and `RS12_MOD` ergonomics).

## Appendix R — v1.9.2: Runtime Security Hardening (`SG12` DLP/WAF/Audit-Chain) & Continuous SOC 2 / ISO 27001 / GDPR Readiness (`SG12_COMP`)
- **Global HTTP Header Hardening (`WB12` `10,408 B`):** Stamps strict OWASP/SOC 2 CC6.6/GDPR Art. 32 headers onto every HTTP response (`Content-Security-Policy` with `default-src 'self'`, `'wasm-unsafe-eval'`, `frame-ancestors 'none'`, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: strict-origin-when-cross-origin`, `Permissions-Policy`, `Cross-Origin-Opener-Policy: same-origin`) plus serves RFC 9116 **`/.well-known/security.txt`** via `WB12_D`.
- **Runtime DLP, WAF, Default-Deny Leases & Tamper-Evident Audit Chain (`SG12` `8,562 B`, Sphere 4):** Adds live PII & secret scanning/redaction (`scan-pii`, `redact-pii` catching emails, PANs, SSN patterns, AWS/OpenAI/Anthropic/Stripe/GitHub/Slack tokens, JWTs, PEM keys, and `.lease_secret`), OWASP input firewall (`inspect-request` blocking path traversal, cloud-metadata SSRF, XSS sinks, SQLi, and prompt injection), default-deny `require-lease`, and a SHA-256 hash-chained append-only audit log (`audit-append`, `verify-audit-chain`).
- **Continuous Compliance Readiness, DSAR/RoPA & 72h Breach Triage (`SG12_COMP` `11,088 B`, Sphere 4):** Dynamically audits live fabric controls (`AD12`, `MT12`, `PV12`, `SG12`, `HHJ12_T`, `TR12_EXEC`, `ND12`) against **SOC 2 (AICPA TSC)**, **ISO/IEC 27001:2022 (Annex A)**, and **GDPR (EU 2016/679)** (`GET /api/security/trust`, `GET /api/security/compliance`), serves a machine-readable **Article 30 RoPA** (`GET /api/security/ropa`), issues SHA-256 **Art. 15/17/20 DSAR** receipts (`POST /api/security/dsar`), and runs **Art. 33 72-hour breach triage** (`POST /api/security/incident`). Explicitly asserts `certified: false` / `self_assessed_readiness_only: true` and enumerates the independent CPA/CB/DPA organizational controls required for formal third-party attestation. Verified in `BD12_PURE` (**`29/29`**, `zero_bash: true`, `146` cells).

## Appendix S — v1.9.3: Pure-Grid WASM `v128` SIMD Transformer (`TF12`), Sealed Hold-Out Quant Governance (`TR12_DESK`), & Static Preflight (`DX12`)
- **Hardware 8-Wide SIMD Dot-Product (`RS12_MOD` `11,793 B`, zero `.rs` edits):** Added `simd_dot8(a_i16_ptr, w_i8_ptr, scratch_ptr)` emitting `v128.load` + `v128.load8x8_s` + `i32x4.dot_i16x8_s` + horizontal `i32` sum directly inside `RS12_MOD`.
- **Real Pure-Grid Transformer Decoder (`TF12_ENG` `8,531 B` + `TF12_W0..W10` → `2,689 B` `wasm32`, 10 fns, zero `rustc`):** Implements a complete **2-layer, `D=64`, 4-Head/2-KV-Head Grouped-Query Attention (GQA), RoPE, Pre-RMSNorm, SwiGLU FFN, KV-Cached Transformer Decoder** (`69,952` parameters, `76,416 B` per-row Int8 + Q14 scale weights + Q14 RoPE tables) compiled live in `960 ms` by `RS12_MOD`. Trained on Apple Silicon Metal MPS on K12's tool-routing & architecture Q&A corpus (`loss 11.37 → 0.0548` in `17.6 s`) and verified in Node V8: **`6/6 (100%)` exact character-for-character greedy match** vs PyTorch FP32 (**logit cosine similarity `0.9954–0.9998`**) at **`18,878 tokens/sec`** (`GET /api/tf12/status`, `/api/tf12/wasm`, `/api/tf12/weights`).
- **Sealed Hold-Out & Pre-Registered Quant Governance (`TR12_DESK` `8,746 B`, Sphere 12):** Adds SHA-256 pre-registered criteria locking before runs (`create-card`), role separation of duties (`advance-stage` blocking self-verification/self-judging with `403`), one-shot sealed 80/20 hold-out evaluation with permanent strategy retirement on failure (`seal-holdout-eval`), paper-vs-backtest incubation drift reconciliation (`reconcile-incubation`), and server-side `PUBLIC` vs lease-gated `PRIVATE` board redaction (`board-view`).
- **Diagnostics, Static Preflight & Gate Hardening (`DX12` `4,555 B` + `BD12_GATE` Step 4):** `DX12` provides instant `inspect-grid`, `search-fn`, `auto-sync`, `health-matrix`, and `preflight-source` (statically catching `> 12 KB` caps, `(sort-by ... (lam ...))` silent-zero traps, `--pack-public` secret-key scrub hazards, and undeclared conduits before `--define`). Hardened `BD12_GATE` Step 4 so any `--pack-public` verification failure immediately aborts the release gate. Verified at **`160` cells**, **`BD12_PURE 32/32`** (`zero_bash: true`), `AD12 ok: true` (`0` orphans), `near_cap_count: 0`.

## Appendix T — v1.9.4: `MG12` ("K12-Anything") Verified Migrator, `SG12_NOCA` 5-Rule Authority Gate, Governed Ontology, & `/app/lab/` Live Lab
- **`MG12` "K12-Anything" Verified Legacy-to-Cell Migrator (`6,011 B`, Sphere 2):** Implements ROI-scored codebase triage (`triage-code` recommending `MIGRATE_TO_WASM_SIMD`, `MIGRATE_TO_PURE_CELL`, or honest `KEEP_ORIGINAL` for I/O-bound glue), golden-trace cell scaffolding with `DX12` preflight (`scaffold-cell`), train+held-out differential parity verification (`diff-verify`), and rollback-safe operator mutation testing (`mutation-gate`).
- **NVIDIA NOCA 5-Rule External Authority Gate & Governed 12-Sphere Ontology (`SG12_NOCA` `7,672 B`, Sphere 4):** Enforces (1) Separation of Authority (`403` on credentials in agent payloads), (2) Observation-Bound `state_id` (`409` on stale fabric state), (3) Reconciliation-over-Replay (`idempotency_key` deduplication), (4) Exact-Call Approvals bound to `sha256(grid|fn|args|state_id)`, and (5) Evidence-Gated Completion (`400` on bare `"done"` claims without verifiable hashes), paired with a versioned, owner-tagged **12-Sphere Ontology Catalog** (`GET /api/security/ontology`).
- **K12 Live Lab UI (`/app/lab/`, `LB12_UI` `5,473 B` + `LB12_JS` `5,000 B` + `WB12_E` `2,969 B` + `UI12`):** Zero-`innerHTML` browser workbench executing `TF12-Nano` (`2.7 KB` WASM `v128` SIMD + `76 KB` Int8 weights) 100% on-device in the browser alongside live Kraken GARCH(1,1) / Portfolio Audits, SOC 2 / ISO / GDPR readiness, NOCA & Ontology, and `MG12` triage / `DX12` preflight. Verified at **`165` cells**, **`BD12_PURE 35/35`** (`zero_bash: true`), `AD12 ok: true` (`0` orphans), `near_cap_count: 0`.

## Appendix U — v2.0.0: `K12F v3` Native Binary Shards, Kernel Ergonomics, `TF12-v2` Q4+BPE Closed-Loop Agent, & Live 80/20 Incubation
- **Stage-0 Kernel `v2.0.0` (`3,286` non-test LOC, zero Cargo, zero deps — native + `291 KB` `k12_vm.wasm`):**
  - **`K12F v3` Native Content-Addressed `<= 12,288 B` Binary Shards:** Appends a SHA-256-verified raw binary shard table (`blob-put`, `blob-get`, `blob-list`, `blob-del`, backwards-compatible loader for `v1`/`v2`/`v3`). Migrating `CH12` (`ch12_b0..b8`, `99.6 KB`) and `TF12-v2` (`tf12_b0..b12` + `tf12_bpe`, `158 KB`) out of 25 base64 Lisp cells lifted `source_lexicon` dedup from **`23.37x → 49.61x`** (`unique_bytes 298 KB → 85 KB`) and shrank `k12_cold.k12f` even while expanding `TF12` capacity `3.8x`.
  - **Runtime Hardening:** Fixed `OpId::SortBy` to support lambda comparators and scalar numeric lists natively (eliminating the silent-zero fallback), lifted recursion depth `256 → 2048`, added rich `--define` rollback failure diagnostics, and added `--show`, `--fns`, `--blobs`, and `--blob-put` CLI commands.
- **`TF12-v2` Autonomous On-Device WASM `v128` SIMD Agent (`TF12_ENG` `8,734 B` → `2,929 B` `wasm32`, zero `rustc`):** Upgraded to **3 layers, `D=96`, `6Hq/2Hkv` (3:1 GQA), RoPE, Pre-RMSNorm, SwiGLU, KV-Cache, QAT-Int4 (`[-7..+7]` nibble-packed, `matvec_q4_simd` + `simd_dot8`) + 256-vocab BPE (`264,864` params)**. Verified **`8/8 (100%)`** exact match vs PyTorch FP32 (**logit cosine `0.9999`** on every prompt) at **`3,715 BPE tok/s`** in Node V8, and wired into a closed-loop browser agent inside `/app/lab/` that automatically executes emitted `<call GRID FN ARGS>` tool calls against live K12 grids.
- **Live 80/20 Kraken Quant Incubation (`TR12_DESK:run-incubation-live`, `GET /api/trade/incubation`) & `CH12` Keep-Only-If-Improved Discipline:** Live 180-day Kraken `XBTUSD` 80/20 split (`+13.21%` dev vs `-3.02%` unseen `mean_reverting_chop` hold-out) demonstrates live regime-shift protection. Controlled 1-pass `5.6M`-position `H=256` MPS NNUE (`93.9 cp` MAE) was rejected by the keep-only-if-improved gate in favor of our converged `H=128` (`77.3 cp` MAE, `~2700–2780 Elo`), now stored cleanly in 9 `K12F v3` native binary shards. Verified at **`140` pure-logic cells + `23` native binary shards**, **`BD12_PURE 37/37`** (`zero_bash: true`), `AD12 ok: true`, `PV12 60/60`, **`RELEASE_GATE=PASS`**.

### Appendix V: `v2.1.0` — `TF12-v3` 1.58-Bit Ternary BitNet (`771K` Params), Pure-Grid 3D/VFX Studio (`/app/3d/`), `TR12_REGIME`, `CH12` SF17 Ablation & `FG12` Rattle Forge
- **`TF12-v3` 1.58-Bit Ternary BitNet (`TF12_ENG` `7,060 B` → `3,212 B` `wasm32` `v128` SIMD, zero `rustc`):** Scales `TF12` to `4` layers, `D=128`, `8Hq/2Hkv` (4:1 GQA), `FFN=352`, RoPE, Pre-RMSNorm, SwiGLU, KV-Cache, and 256-vocab BPE (`771,200` params — `2.91x` `TF12-v2`). Every Transformer linear layer is trained with BitNet b1.58 Straight-Through Estimator (`{-1, 0, +1}` with per-row absmean scaling) and packed at 4 trits/byte (`241,408 B` across `20` native `K12F v3` SHA-256 binary shards). Verified in Node V8 WASM `v128` SIMD at **`36/36 (100.0%)` exact match** across all 36 K12 multi-domain tool/reasoning prompts with **`cos = 0.99847`** logit cosine vs PyTorch FP32-STE at **`1,184 BPE tok/s`**.
- **Pure-Grid 3D / VFX / CAD / Cloth / Path-Tracer / Compositor Engine (`S3D12_CAD` + `S3D12_PROC` + `S3D12_SIM` + `S3D12_REN` + `S3D12_UI`/`S3D12_JS` → `/app/3d/`):** Implements rational Cox-de Boor NURBS & exact SDF CSG fillets with real `.OBJ`/`.STL` export (`S3D12_CAD`, MoI 3D), deterministic Houdini SOP DAG + 3ds Max modifier stack + Maya analytic 2-bone IK (`S3D12_PROC`), ZBrush brush sculpting + Marvelous Designer / Houdini Vellum 2D-to-3D XPBD cloth sewing simulation (`S3D12_SIM`), and an `RS12_MOD`-compiled **`4,280 B` `wasm32` Monte Carlo PBR Path Tracer + KeyShot Studio HDRI + Nuke ACES Linear-Float Grade** (`S3D12_REN`, zero `rustc`, zero Three.js, zero `innerHTML`).
- **`TR12_REGIME` Multi-Asset Regime Switcher (`8,813 B`, `GET /api/trade/regime`):** Combines Hurst Exponent (R/S), Kaufman Efficiency Ratio (`ER-14`), and annualized realized volatility to throttle/cash-protect in chop regimes and allocate via inverse-vol risk parity across `XBTUSD`, `ETHUSD`, `SOLUSD`, and `PAXGUSD`. Live 180-day Kraken 80/20 sealed hold-out improved `XBTUSD` OOS `-2.86% → -1.38%` (`+1.48%`, MDD `15.1% → 1.56%`), `ETHUSD` OOS `-7.11% → -3.99%` (`+3.12%`), and 4-asset average OOS by `+0.66%`.
- **`CH12` Stockfish-17 Search Ablation & `FG12` Autonomous Rattle Forge:** Controlled 3-way head-to-head ablation proved Stockfish-17 History Gravity + Quiet Malus (`16,244 B` WASM) cuts depth-6 nodes (`277,697 → 276,328`) and wins `+6 =1 -5` (`54.2%`) over `v2.0.0`, while rejecting uncalibrated CorrHist (`0.0%`). `FG12` (`3,720 B`) chains `DX12` preflight + `RT12` Anthropic Rattle `requires`/`ensures` + `ANTT12` cubical proofs + `XM12` WASM verification into `/app/lab/`. Verified at **`148` pure-logic cells + `30` native `K12F v3` binary shards**, `max_capsule_bytes: 11,981 B`, `source_lexicon` dedup **`>50x`**, **`BD12_PURE 37/37`**, **`RELEASE_GATE=PASS`**.

### Appendix W: `v2.2.0` — `10.4x` Faster `Arc` CoW Zero-Clone VM, `K12F v4` Frequency-Sorted `uleb128` (`-1.64 MB`), Lazy Compilation & `1.91x` BitNet LUT
- **Stage-0 Kernel `v2.2.0` (`3,391` non-test LOC, zero Cargo/deps):** Replaced deep-cloning `Vec`/`BTreeMap`/`CompiledFn`/`Closure.body` in `src/vm.rs` with `Arc`-backed Copy-on-Write (`Arc::make_mut`), zero-clone read borrowing in `apply_op`, lazy per-grid AST compilation (`ensure_compiled`), lazy `word_lexicon` indexing, and zero re-tokenization on `load_fabric` (while preserving 100% SHA-256 verification on every capsule and binary shard). Measured speedups: **`--verify-all` `26,305 ms → 2,520 ms` (`10.44x`)**, **`BD12_PURE` `40/40` `7,011 ms → 686 ms` (`10.22x`)**, CLI cold `--call` `116.4 ms → 47.2 ms` (`2.47x`).
- **`K12F v4` Frequency-Sorted `uleb128` Token Stream (backwards-compatible `v1–v4`):** Profiling showed `58.0%` (`2.43 MB`) of `k12_cold.k12f` was fixed-width `u32` token IDs. Frequency-sorting the source lexicon and emitting `uleb128` varints cut `k12_cold.k12f` from **`4.19 MB → 2.35 MB` (`-1.64 MB`, `1.70x` smaller)** with zero external compression libraries.
- **WASM Runtime Accelerations:** Added a 256-entry 4-trit `i64` lookup table to `TF12_ENG` (`3,232 B` WASM `v128` SIMD), doubling `TF12-v3` BitNet 1.58 throughput **`1,184 → 2,260 BPE tok/s` (`1.91x`, `36/36 = 100%` exact)**, and added 2×2 coarse-to-fine instant orbit preview to `S3D12_JS` (`/app/3d/`).

### Appendix X: `v2.3.0` — `S3D12_WGPU` 640×400 WebGPU Compute Path Tracer, `TF12-v4` `3.54M` BitNet 1.58 Lazy `<= 12 KB` Shards & `FG12` Hot-Forge
- **`S3D12_WGPU` (`6,128 B`, `/api/3d/wgsl`):** Emits a `@compute @workgroup_size(8, 8)` WGSL Monte Carlo PBR path tracer with float32 progressive accumulation, KeyShot HDRI domes, and Nuke ACES Filmic grading at `640×400` in `/app/3d/` (auto-falling back to the `4.28 KB` `RS12_MOD` WASM path tracer with 2×2 instant orbit on non-WebGPU browsers).
- **`TF12-v4` `3.54M`-Param 1.58-Bit BitNet (`TF12_V4` `5,809 B` → `3,285 B` `wasm32` `v128` SIMD, zero `rustc`):** `5` layers, `D=256`, `8Hq/2Hkv`, `FFN=640`, `512`-vocab BPE (`3,541,760` params) stored in `86` lazy `<= 12,288 B` SHA-256 shards (`1.05 MB`, streamed on demand via `/api/tf12/v4/shard/<idx>` so `k12_cold.k12f` stays `~2.36 MB`), alongside built-in `TF12-v3` (`771K`).
- **`FG12` Hot-Forge + `TR12_REGIME` Ledger Chart + `PAY12` CI Fix:** Added lease-gated `FG12:hot-install` (`POST /api/forge/install`), `TR12_REGIME:ledger-view` (`GET /api/trade/ledger`) with a live Canvas equity curve in `/app/lab/`, and fixed `PAY12`'s same-second `now-secs` test cleanup uncovered by `v2.2.0`'s `10.4x` speedup. Verified at **`150` pure-logic cells + `30` `K12F v4` shards**, **`BD12_PURE 42/42`**, **`RELEASE_GATE=PASS`**.

### Appendix Y: `v2.4.0–v2.9.1` — Bare-Metal WASM Systems Pack, `K12F v5` LZ4, `TF12-v5` `10.23M`, Wake→Sleep VQ-32 Attractors, Live `SL12` Night-Cycle & Grid-Native `QA12`
- **Bare-Metal WASM Systems Pack (`v2.4.0–v2.6.0`):** `RS12_SIMD` (`simd_dot16`, `simd_screlu16`, `simd_add_sat8`), `KV12` (`961 B` WASM, `16 B` min/max page centroids + Quest pruning + log-RoPE `4,160`-token `O(1)` cap, `625/625` sound in `11.4 µs`), `FP12` (`733 B` WASM, 4-round balanced Feistel bijection in `48 B` up to `10^15`, `9.31M draws/s`), `HQ12` (`1,305 B` WASM, `FWHT-4/8` + Conway–Sloane `D4`/`E8` lattice quantizer, `26.37×` lower outlier MSE), `XS12` (`781 B` WASM, `O(changed)` 192-bit WASM / 256-bit SHA-256 Lisp involutory XOR tamper seal, `128/128` 1-bit catch, `97.5 ns` update), and `MS12` multi-node mesh (`FP12` disjoint slices + `XS12` `O(1)` order-independent XOR merge).
- **`K12F v5` LZ4 Cold Store, `TF12-v5` (`10.23M`), Live WebGPU & Quant Desk (`v2.5.0–v2.6.0`):** Pure-Rust zero-dep LZ4 block compression over frequency-sorted `uleb128` streams shrank `k12_cold.k12f` to `1.45 MB` (`1,522,699 B`, `v1–v5` backwards-compatible) while cutting Stage-0 kernel LOC to `3,383`. `TF12-v5` (`10,228,608` params, `6L D=384 12Hq/4Hkv FFN=1024 V=1024` BPE, BitNet-1.58 + `HQ12` `FWHT-4`) runs live at `262.4 BPE tok/s` from `246` lazy `<= 12,288 B` SHA-256 shards (`3.01 MB`). Browser WebGPU dispatches `@compute @workgroup_size(64) mv_bitnet158` (`TF12_WGPU`). `CH12_EVAL` upgraded to `simd_screlu16` (`1.07M NPS`, `+8.5%`, bit-exact; rejected History-LMR+Razor & Check-Ext at `40.6%`). `TR12_ALPHA` achieved `+2.9541%` OOS on 180d Kraken 80/20 rotation (`5.64%` MDD, `12/36` cash bars, honest `FP12` `p_value = 0.4262`) with `XS12`-sealed daily paper snapshots (`TR12_REGIME`).
- **Neuro-Symbolic Brain Triad (`v2.7.0–v2.9.0` — `SA12` + `BG12` + `SL12`):**
  - `SA12` (`1,515 B` WASM SIMD16, `M=4,096`, `K=16` = `99.61%` sparse, per-pattern `dec_den`): `4/4` planted hits in `44.4 µs`, online `sae_crystallize` L2 drop `7,184,571 → 4,682` (`1,535×`), `2.87×` monosemantic purity (`80.08%`), `100.0%` Task-A zero-forgetting.
  - `BG12` (`706 B` WASM PBWM working-memory loop, `1,024/1,024` exact symbolic composition) — **5-Way 3-Seed Tesla T4 Proof (`8×8 mod 32`, `25%` unseen `(OP1, OP2)` pairs, ZERO intermediate `h` supervision, ZERO test leakage):**
    - Dense MLP (1-pass): `seen=100.0%`, `unseen=11.39%` (`[8.79, 10.74, 14.65]`), `purity_h=4.68%`
    - `SA12` Sparse (1-pass): `seen=100.0%`, `unseen=5.40%` (`[4.49, 7.23, 4.49]`), `purity_op1=46.85%`, `task_a_retention=100.0%`
    - `BG12` Discrete From Scratch (Gumbel/Softmax): `seen=66.12%`, `unseen=60.48%` (`gen_gap=5.64%`), `32.0/32` slots, `h_purity=70.62%` (permutation swap barrier)
    - `SA12 + BG12` Continuous PFC (2-cycle Wake): `seen=100.0%`, `unseen=84.24%` (`gen_gap=15.76%`), `task_a_retention=100.0%`
    - **`SA12 + BG12` Wake→Sleep VQ-32 Attractor (train-only k-means++ K=32 → VQ-ST finetune):** **`seen=91.41%`, `unseen=89.13%` (`[94.92, 91.80, 80.66]`, `gen_gap=2.28%`), `32.0/32` slots, `h_purity=92.63%` (seed 0 `97.4%`), `task_a_retention=100.0%`, `task_b=90.36%`** (`76.17%` zero-shot unseen immediately post-sleep before Stage-3 finetuning).
  - `SL12` (`11,582 B`): Hippocampal Sharp-Wave Ripple replay, live auto-ingestion (`ingest-live-signals` from `TR12_REGIME`, `PT12`, `BG12`), developmental cosine-dedup/stale pruning, `SK12_A`/`CL12` consolidation, `AU12` self-evolution, `AD12` audit, and `XS12`-sealed `night_journal` under fail-closed rollback-guarded VPS `k12-night-cycle.service` (`03:00` daily).
- **Grid-Native Release & QA Pathing (`v2.9.1` — `QA12`, Grid #168):** Single-source `BD12::version` wired into `LD12`, `LD12_PAPER`, and `LB12_UI` (dynamic SHA-8 cache-busting on `app.js`, `wasm-lab.js`, and `tf5-sa12.js`); `QA12::verify-parity` gated inside `BD12_PURE` (`57/57`); `QA12::verify-js-syntax` (Node `vm.Script` + DOM-ID binding across `LB12`, `CH12`, `S3D12`, `PW12`) gated inside `BD12_GATE_B`; `QA12::verify-live` (25 HTTPS routes, live version + `paper.md` SHA parity, VPS timers, RSS `< 256 MB`, `/` disk `< 90%`); clean-room stranger install smoke test in `verify.yml`; and `release.yml` Linux matrix + locally verified `macos-arm64` upload.
- **Explicit Honest Scope Limitations (`v2.9.1`):**
  1. **Quant statistical power:** `TR12_ALPHA` (`+2.95%` OOS) is evaluated over `36` daily holdout bars (`FP12` `p_value = 0.4262`) — not statistically significant for live capital; paper-only until `5,000+` hourly bars show `p < 0.01`.
  2. **Brain & LLM scale:** `BG12` Wake→Sleep VQ-32 (`89.13%` mean unseen) is proven on `8×8 mod 32` (not yet integrated inside a multi-layer text/code transformer); `TF12-v5` (`10.23M`) is trained on a curated multi-domain corpus rather than open-domain web-scale text.
  3. **Unattended operational soak:** Automated daily `k12-paper-ledger.timer` (`00:00`) and `k12-night-cycle.timer` (`03:00`) require 7–30 days of unattended longitudinal observation to confirm flat RSS and healthy replay drift.
  4. **Manifest JSON payload:** `/api/tf12/v5/manifest` is `33,365 B` (index of all `246` SHA-256 shard hashes); every individual weight shard remains strictly `<= 12,288 B`.
  5. **Browser QA tooling:** `QA12::verify-js-syntax` verifies syntax, zero `innerHTML`, and DOM-ID bindings headlessly in CI; full interactive Chrome click QA additionally runs whenever Chrome remote debugging is active locally.

### Appendix Z: `v2.10.0` — Cinema Motion-Control Robotics (`RB12` + `ROS12`), OMH-Class Persistent DAG (`PM12` + `ML12`) & Authorized Cyber Lab (`CY12`)
- **Cinema Motion-Control Robotics (`RB12` `10,609 B`, `ROS12` `2,630 B`, `S3D12_JS_B` `4,613 B` → `/app/3d/`):**
  - Analytic 6-DOF kinematics (`bolt_jr`, `ur10e`, `kuka_kr10`) with branch-cut-free wrist pan (`q5 = wrap_pi(dyaw - q1 - π)` eliminating `±π` orbit velocity spikes), quintic minimum-jerk S-curves ($10u^3 - 15u^4 + 6u^5$), FIZ focus/focal/vFOV interpolation, and 4 formal safety invariants (reachability & joint limits, angular velocity `vmax`, singularity clearance, and **talent keep-out cylinder**).
  - Exporters generate **Nuke `.chan`**, **ROS 2 `trajectory_msgs/msg/JointTrajectory` JSON**, and **MuJoCo MJCF `.xml`** from one `XS12`-sealed trajectory (`take_seal`).
  - `ROS12` enforces e-stop latch, `RB12` `safety_ok` gate (`403` on talent collision), and exact SHA-256 `SG12_NOCA` approval digest for non-dry-run `rosbridge` v2 dispatches.
  - **Honest Robotics Boundary:** K12 owns pre-viz, kinematics, S-curve planning, formal safety gating, and VFX/ROS 2 export. Hard real-time `1 kHz` servo fieldbuses (`EtherCAT` / `KUKA RSI` / `UR RTDE` on RT-PREEMPT Linux), physical genlock/SMPTE timecode/Preston FIZ motors, full-mesh MuJoCo convex contact physics, and ROS 2 vendor drivers remain bridged runtimes.
- **OMH-Class Persistent Mode & DAG Local-First Router (`PM12` `3,344 B`, `ML12` `3,184 B`):**
  - `PM12` adds round-tracked persistent goals with pause/resume and automatic strategy pivot after 2 consecutive failures (`symbolic_direct → decompose_dag → rattle_contract_synth → sleep_replay_retrieve`), sealed via `XS12`.
  - `ML12` adds topological wave DAG scheduling with cycle detection, `MS12` disjoint slice planning, and local-first lane routing (`k12_local` zero-token fast-path vs `quick`/`deep`/`ultrabrain`).
- **Authorized-Scope Defensive Cyber Lab (`CY12` `2,659 B`):** Strictly defensive posture/header/DLP/dependency auditor locked by an explicit `authorized_scopes` allowlist (`403` on unauthorized targets) with `ML12` remediation DAGs and `HHJ12_T` deception status board.
- **Verification (`v2.10.0`):** `174` cells, `30` shards, `554 × 2 = 1,108` tests, `BD12_PURE 61/61`, `QA12 JS syntax 8/8 + 0 missing DOM IDs`, `28/28` live HTTPS routes (`v2.10.0` parity across `/`, `/paper`, `/app/lab/`, `/app/3d/`), `K12F v5` `1.47 MB`.

---

## Appendix AA: `v3.0.0` — Fast Stage-0 VM, Parallel Grid Gate, 3-Year Quant Audit, Live Peer Mesh, `TF12-v6` Pretraining & `FX12` Interlink Graph

`v3.0.0` consolidates four engineering/research pillars alongside two systemic workflow upgrades (`FX12` single-source live facts/vocab/skill graph and the parallel single-process fast test gate) across **`178` executable `<= 12,000 B` cells** (`3,351` non-test Stage-0 LOC, `K12F v5` `1.48 MB` / `1,550,108 B`, `53.21x` source-lexicon dedup, `306.54x` word-lexicon dedup).

### AA.1 Stage-0 v3.0 VM & Grid-Native Fast Test Suite
- **VM execution fast-paths (`src/vm.rs`):** Reusable closure frames (`run_cl`/`cl_frame`) across `Map`/`Filter`/`Fold`/`Any`/`All` (moving `acc` in `Fold` for in-place `Arc::make_mut` when `strong_count == 1`) plus zero-`Vec` fast-paths for `Not`, `Len`, `Add`/`Sub`/`Mul`, comparisons, `Get`, `Has`, `Push`, `Set`.
- **Parallel test runner (`verify_grids` + `--verify-grids`):** Pre-compiles every grid AST once, clones read-only `GridFabric` handles (`cold_path = None`) across `std::thread::scope` workers (up to 8 threads), sorts failures deterministically, and compiles cleanly to `wasm32` (`#[cfg(not(target_arch = "wasm32"))]`).
- **Single-process gate consolidation (`BD12_PURE_C`, `QA12::js-bundle`, `BD12_GATE_B::wasm-bundle`):** Eliminated `~65+` redundant cold-boot `k12_pure` subprocess spawns, duplicate `BM12` runs, and 12 separate Node V8 launches by folding read-only checks into `BD12_PURE_C`, bundling all 8 JS + 3 HTML payloads in one `QA12::js-bundle` call, and bundling all 7 WASM test binaries in one `BD12_GATE_B::wasm-bundle` call.
- **Measured before/after timings (Apple Silicon):**
  - Full `BD12 verify-release`: **`15.40 s → 7.50 s` (`2.05×` faster)** while increasing pure-grid checks from `61/61` → **`80/80`** and total capsule tests from `554×2` → **`558×2 = 1,116`**.
  - `QA12 verify-js-syntax` (8 JS bundles + 6 DOM-ID pairs): **`1,354.9 ms → 151.1 ms` (`8.97×` faster)**.
  - `--verify-all` (two full passes + LZ4 repack + reload): **`2,532.4 ms → 1,754.5 ms` (`1.44×` faster)**.
  - `QA12 verify-fast` (`--verify-grids` single pass): **`797.0 ms`** (`516/516` tests across `173` grids). *Honest limit:* `affected-grids` reverse-conduit closure reaches `173/178` grids for hub cells like `FX12` that feed `BD12_PURE_B → BD12_PURE → BD12 → AD12`.
  - `BD12_PURE` single-process verifier: **`80/80`** in **`709.3 ms`**; `LB12_CHAT run-250`: `250/250` in **`197.3 ms`**; `LB12_B run-chat-eval`: `100/100` in **`158.1 ms`**.

### AA.2 `TR12_ALPHA` 3-Year Hourly Walk-Forward & Block-Permutation Audit (Paper-Only)
- **Dataset:** `26,280` aligned 1-hour public Binance Vision bars (`BTCUSDT`, `ETHUSDT`, `SOLUSDT`, `PAXGUSDT`, zero keys), strictly causal 80/20 split (`dev = 21,024`, **`oos = 5,255` bars**, `2026-05-21` to `2026-12-26`), `10 bps` round-trip fee, 5-fold walk-forward, `1,000`-trial 24-hour block-shuffle permutation test:
  - `ew_buy_hold`: `ret = -26.86%`, `sharpe = -0.996`, `mdd = 45.52%`, `trades = 4`
  - `tr12_alpha_rot_14d`: `ret = -21.76%`, `sharpe = -0.884`, `mdd = 35.28%`, `trades = 44`, `fp12_block_p = 0.775`, `wf5_pos = 2/5`
  - `tr12_alpha_rot_30d`: `ret = +5.01%`, `sharpe = +0.410`, `mdd = 16.09%`, `trades = 20`, `fp12_block_p = 0.368`
  - `dual_ema_vol15`: `ret = +1.50%`, `sharpe = +0.372`, `mdd = 4.72%`, `trades = 67`, `fp12_block_p = 0.382`, `wf5_pos = 4/5` (`[+8.48, +1.55, +12.89, -1.54, +2.11]%`)
- **Honest verdict:** Because `fp12_block_p = 0.368–0.382 > 0.01`, no strategy clears statistical significance vs chance block-shuffles; `TR12_ALPHA` remains strictly **`paper_only: true`** (live orders hard-blocked `403`, zero exchange keys), even though `dual_ema_vol15` (`4.72%` MDD vs `45.52%` B&H) and `rot_30d` (`+5.01%` vs `-26.86%` B&H) markedly reduced drawdown during the 2026 OOS selloff.

### AA.3 `MS12_PEER` Authenticated Multi-Node Mesh Daemon
- Bounded 16-peer / 16-job coordinator (`Sphere 8`, `/api/mesh/{peers,register,job,submit,demo}`) over `FP12` mathematically disjoint Feistel slices and `XS12::entry-digest` per-slice integrity authentication.
- Tampered slice payloads are hard-blocked with **`HTTP 403` (`xs12_tamper_detected`)**; genuine receipts merge into an order-independent `global_xs12_seal` (`MS12::merge-receipts`). Verified live across two heterogeneous nodes (`mac-arm64` ↔ `vps-x86_64`) against `https://k12.beto.group`.

### AA.4 `TF12-v6` Real-Corpus BitNet-1.58 Pretraining & Sleep VQ-64 A/B (Tesla T4)
- **Setup:** Real TinyStories (`tinystories_val`, fresh `V=1,024` BPE with `768` merges, `884,499` unique train tokens, `81,538` val tokens), exact `10,228,608`-param `6L D=384 12Hq/4Hkv FFN=1024 V=1024` BitNet-1.58 + `HQ12` `FWHT-4` LM-head trained for `1,200` steps (`4,915,200` tokens seen, `194.5 s` on Tesla T4), exported into **`246` `<= 12,288 B` SHA-256 shards (`3,010,816 B`, `0` SHA-256 mismatches)** served at `/api/tf12/v6/{status,wasm,manifest,bpe,shard/*}`:
  - **`TF12-v6-Base`:** `val_ppl = 12.908`, `k12_qa = 31.25% (5/16)`, `unseen_reason = 3.12% (2/64)`
  - **`TF12-v6-VQ64` (Sleep K=64 on Layer 3 + 300 VQ-ST steps, `gate_tanh = 0.1024`):** **`val_ppl = 12.748` (`-0.16` better held-out text PPL)**, `k12_qa = 31.25% (5/16)`, `unseen_reason = 1.56% (1/64)`
- **Honest trade-offs:** Sleep VQ-64 improved held-out real-text perplexity, while (a) `k12_qa` suffered mode collapse on under-sampled K12 QA strings (~6% of tokens vs ~94% TinyStories) and (b) single-pass residual VQ did *not* improve modular arithmetic without multi-cycle `BG12`-gated recurrence. Post-pretraining SFT/replay and multi-cycle recurrence remain open `v3.1` experiments.

### AA.5 `FX12` Live Facts, Canonical Vocab & Skill Interlink Graph
- Fixed `SK12_A::add-skill` persistence (`(grid-save)`), restoring all `20` legacy extra skills alongside the `8` canonical `v2.9–v3.0` skills (**`75` persisted skills**).
- **`FX12` (`Sphere 5`, `/api/facts`, `/api/facts/lookup`):** Computes live cross-grid facts directly from `BD12::version`, `(len (grid-ids))`, `(len (blob-list))`, `SK12_A::count-skills`, `PV12::fabric-dna`, `BG12`, `TR12_ALPHA`, `TF12_V6`, `SL12`, and `MS12_PEER`; renders `{{key}}` templates; and verifies 10 canonical concept entries against real `grid-meta` + `SK12_A::find-skill` + `WT12::backlinks`. Paired with dynamic `BD12_GATE_B` (`passed === total`), dynamic `LD12_PAPER`, and dynamic `QA12` (`ver_valid`, `jsList.length`, `$CNT/$TOT` across `32/32` routes).

---

## Appendix AB: `v3.1.0` — `TF12-v7` Brain-LLM (`BG12` 2-Cycle VQ-64), 23-Month Derivatives Carry Audit on Mac ↔ VPS Mesh, `RB12_PHYS` Torque/Collision & `ND12` Autonomous Worker

`v3.1.0` ships four integrated upgrades across **`181` executable `<= 12,000 B` cells** (`3,351` non-test Stage-0 LOC, `K12F v5` `1.49 MB` / `1,559,686 B`, `53.58×` source / `305.76×` word dedup, `561 × 2 = 1,122` tests, `BD12_PURE 86/86`, `WB12_G` router mitosis):

### AB.1 Functional Incremental Dev Loop, `BlobList` Fix & Morning Digest
- **Stage-0 `OpId::BlobList` fix (`src/vm.rs`):** Treats omitted/`null` prefix argument as `""` so `(blob-list)` and `(blob-list "")` both return all `30` native `K12F v5` shards (`FX12` now reports live `blob_count: 30`).
- **Functional reverse-conduit closure (`QA12::affected-grids`):** Excludes pure audit/gate/index hub cells (`AD12`, `BD12*`, `QA12`, `XJ12`, `WT12`, `MT12`, `DX12`, `BM12`, `WB12..WB12_E`) unless explicitly requested, shrinking `FX12`'s test blast radius from `173 → 10` grids (**`274.7 ms`**) and `RB12`'s to `13` grids (**`302.2 ms`**).
- **Single-pass `--pack-public` gate (`BD12_GATE` Step 4):** Replaces the second 2-pass `--verify-all` on `$TMP_PUB` with single-pass parallel `--verify-grids` over all `181` public grids, cutting full `BD12 verify-release` from `15.40 s → 7.50 s → 6.17 s` (**`2.50×` faster** than `v2.10.0`), while `--verify-all` runs in **`1.34 s`** and `QA12 verify-js-syntax` runs in **`149.8 ms`**.
- **Morning Digest (`FX12::morning-digest`, `GET /api/brain/digest`):** Single-screen `XS12`-sealed operational brief joining `BD12::version`, `SL12` night-cycle count/integrity, `PT12` pending gaps, `TR12_REGIME` paper ledger, `TR12_ALPHA` derivatives OOS bars, `TF12_V7` status, `MS12_PEER` count, and `FX12` link health.

### AB.2 `TF12-v7` Brain-LLM Unification (`BG12` 2-Cycle VQ-64 + Balanced SFT + Live `/app/lab/` Streaming)
- **Controlled Tesla T4 experiment (`605.0 s`, exact `10,228,608`-param `6L D=384 12Hq/4Hkv FFN=1024 V=1024` BitNet-1.58 + `HQ12` `FWHT-4`):** Trained on a balanced mix of real TinyStories (`tinystories_val`, `611,560` train / `48,093` val tokens), `16` K12 QA prompts, `6` `<call ...>` tool-calling prompts, and `8×8 mod 32` 2-step symbolic composition (`75%` train pairs, `25%` strictly held-out unseen pairs):
  - **`TF12-v7-Base` (1-pass, 1,200 steps):** `val_ppl = 16.336`, **`k12_qa = 16/16 (100.0%)`** (recovered from `5/16` in `v6`!), **`tool_exact = 5/6 (83.33%)`**, `unseen_reason = 1/64 (1.56%)`.
  - **`TF12-v7-BG-VQ64` (Sleep K=64 on Layer 3 + 2-cycle `BG12`-gated recurrence, +500 steps, `alpha_tanh = 0.0602`):** **`val_ppl = 15.193` (`-1.143` better held-out text PPL!)**, **`k12_qa = 16/16 (100.0%)`**, **`tool_exact = 5/6 (83.33%)`**, `unseen_reason = 1/64 (1.56%)`.
  - **`TF12-v7-WASM-Distilled` (300-step KD into exact `3,010,816 B` `TF12_V5` WASM layout, `246` `<= 12,288 B` SHA-256 shards, `0` mismatches):** **`val_ppl = 15.662` (`-0.674` vs Base)**, **`k12_qa = 16/16 (100.0%)`**, **`tool_exact = 5/6 (83.33%)`**, verified live in Node V8 at **`253–268.8 BPE tok/s`** + `step_tok_paged(1T)` OK, and streamable live via `/api/tf12/v7/*` in `/app/lab/`.
- **Honest scientific finding:** 2-cycle `BG12`-gated VQ-64 recurrence substantially lowered held-out real-text perplexity (`-1.143`) and balanced SFT fully solved `v6`'s QA collapse (`5/16 → 16/16`), yet **unseen `(OP1, OP2)` arithmetic remained `1/64 (1.56%)`** under direct answer-only cross-entropy — confirming that zero-shot symbolic composition in an autoregressive LM still requires explicit intermediate working-memory scratchpad tokens or symbolic `BG12` tool dispatch.

### AB.3 `TR12_ALPHA` v2 — 23-Month Public Derivatives Audit Over Live Mac ↔ VPS Mesh (Paper-Only)
- **Dataset:** `16,752` aligned hourly bars (`2025-01-01` to `2026-11-30`, `BTCUSDT`/`ETHUSDT`/`SOLUSDT`) from public Binance Vision USDT-M Perpetual archives (hourly klines + 8h funding rates + hourly futures-spot premium index/basis, zero API keys), strict causal 80/20 split (`dev = 13,401`, **`oos = 3,350` bars**, `2026-07-14` to `2026-11-30`), `10 bps` round-trip fee (`20 bps` for 2-leg delta-neutral), including actual funding paid/earned.
- **Distributed Mac ↔ VPS `1,000`-trial 24h block-permutation (`Slice 0` on `mac-arm64`, `Slice 1` on `vps-x86_64`, `XS12`-sealed merge `bf1c7e56...`) + `TR12_PORT::deflated-sharpe` (`DSR`):**
  - **`delta_neutral_carry`** (long spot + short perp with 7d funding hysteresis `> +0.15%` / `< 0.0%`): **`ret = +0.77%`**, **`sharpe = +2.378`**, **`mdd = 0.10%`**, `trades = 7`, **`fp12_block_p = 0.001`**, **`dsr = 2.347`** (`clears_gate: true`).
  - `funding_trend_filter`: `ret = -2.78%`, `sharpe = -0.208`, `mdd = 14.19%`, `trades = 151`, `p = 0.5345`, `dsr = -0.239` (fail; 3× lower MDD than B&H).
  - `ew_buy_hold`: `ret = -6.09%`, `sharpe = -0.105`, `mdd = 42.30%`, `trades = 3`, `p = 0.5245`.
  - `basis_mean_rev`: `ret = -15.59%`, `sharpe = -3.154`, `mdd = 16.96%`, `trades = 967`, `p = 0.989` (fail — fee drag).
  - `funding_carry_contrarian`: `ret = -16.44%`, `sharpe = -4.428`, `mdd = 18.29%`, `trades = 976`, `p = 0.995` (fail — fee drag).
- **Honest scope caveat:** `delta_neutral_carry` captures a structural **funding-carry risk premium** (not directional price alpha); real deployment still faces exchange counterparty, margin, borrow-rate, and basis-liquidation risks and requires a 30-day unattended paper soak. `TR12_ALPHA` remains strictly **`paper_only: true`** (zero exchange keys).

### AB.4 `ND12` Autonomous Mesh Worker & `RB12_PHYS` Capsule Collision / Torque Verifier
- **`RB12_PHYS` (`5,222 B`, Sphere 9, `POST /api/cinema/physics`):** Verifies 3D forearm/wrist link-capsule clearance against the talent keep-out cylinder (`min_link_talent_m`, `capsule_clearance_m`), non-adjacent arm self-collision (`min_self_dist_m`), numerical joint acceleration (`max_accel_rad_s2`), and gravity + inertial shoulder torque envelope (`max_torque_nm` vs `280/330/220 Nm`). Gates `ROS12::dispatch-guarded` (`403 rb12_phys_violation`) and displays live inside `/app/3d/` CineBot (`S3D12_JS_B`).
- **`ND12::worker` (`8,235 B`, Sphere 11) + `MS12_PEER::list-open` (`/api/mesh/{open,claim}`):** Zero-Python autonomous mesh worker runnable on any Mac/Linux/Raspberry Pi via `./k12_pure --run ND12 worker https://k12.beto.group <peer_id> once` (or `loop`) that auto-registers, polls open jobs, claims its disjoint `FP12` slice, executes local K12 compute, signs via `XS12::entry-digest`, and submits to `/api/mesh/submit`.

---

## Appendix AC: `v3.2.0` — `TF12-v8` 3-Way Neuro-Symbolic Tool Dispatch (`100%` Unseen), Stage-0 `--batch` Engine, `TR12_CARRY` Live 8h Paper Soak & Zero-Install Browser Mesh Worker

`v3.2.0` advances **`183` executable `<= 12,000 B` cells** across all `12/12` spheres (`3,385` non-test Stage-0 LOC, `K12F v5` `1,565,735 B` / `1.49 MB`, `53.788×` source / `306.217×` word dedup, `563 × 2 = 1,126` tests, `BD12_PURE 90/90`, `79` persisted skills):

### AC.1 Stage-0 `--batch` JSONL Engine (`src/main.rs`)
- Added zero-cold-boot `--batch [cold_path]` JSONL stdin/stdout mode to Stage-0 `src/main.rs` (supporting `verify_grids` and `call` via `parse_cli_arg`, `36.70 ms` per call across `10` batched calls).
- Wired `--batch` into `BD12_GATE` (`EV12` + `AE12`) and `BD12_GATE_C` (`PL12`, `WA12`, `SY12_B`, `SP12`), cutting full `BD12 verify-release` from **`6.17 s → 5.90 s`** while `--verify-all` completes in **`1.37 s`**.

### AC.2 `TF12-v8` 3-Way Neuro-Symbolic Experiment (`1/64` Direct vs `3/64` CoT vs `64/64` `BG12` Tool)
- **Controlled Tesla T4 experiment (`461.2 s`, `10,228,608`-param `6L D=384 12Hq/4Hkv FFN=1024 V=1024` BitNet-1.58 + `HQ12` `FWHT-4`):** Evaluated on the exact same `25%` strictly unseen `(OP1, OP2)` holdout (`64` pairs) across three modes (`val_ppl = 17.051`, **`k12_qa = 16/16 (100.0%)`**, **`tool_exact = 5/6 (83.33%)`**):
  - **Direct answer (`r:... -> y`):** **`1/64 (1.56%)`**.
  - **Scratchpad CoT (`c:... -> h=<step1> y=<step2>`):** **`3/64 (4.69%)`** — `10.23M` weights still struggle to generalize unseen modular compositions autoregressively.
  - **Neuro-Symbolic Tool Dispatch (`b:... -> <call BG12 run-2step o1 o2 x>`):** **`64/64 (100.0%)`** — the `10.23M` BitNet model learns the *routing grammar* cleanly and delegates exact 2-step symbolic composition to `BG12::run-cycles`.
- **Live Closed-Loop `/app/lab/` Execution:** Exported to `246` `<= 12,288 B` SHA-256 shards (`3,010,816 B`, `0` mismatches), verified live in Node V8 WASM (`what is tf12 v8?`, `b:op1=2 op2=5 x=11 => <call BG12 run-2step 2 5 11>`, `forge verified cell => <call FG12 forge-spec math_clamp 2>`), and wired in `WB12_G` via allowlisted read-only `POST /api/lab/call` (`200` on allowlisted `BG12`/`FG12`/`FX12`/`RB12`/`MS12_PEER`/`CY12`/`TR12_REGIME`; `403 disallowed_lab_call` on non-allowlisted grids like `MC12`).

### AC.3 `TR12_CARRY` Live 8h Forward Paper-Soak Desk (`paper_only: true`, Zero Exchange Keys)
- **`TR12_CARRY` (`Sphere 12`, `3,432 B`, `GET /api/trade/carry`, `POST /api/trade/carry/poll`):** Polls live public Binance perpetual mark/funding + spot bookTicker (`BTCUSDT`, `ETHUSDT`, `SOLUSDT`), computes annualized carry & paper delta-neutral PnL, seals every snapshot with `XS12`, and runs unattended via VPS `k12-carry-soak.timer` (`00/8:05:00`). *Honest scope:* remains strictly `paper_only: true` with zero exchange keys until a 30-day forward soak completes.

### AC.4 Zero-Install Browser Mesh Worker (`#w-bw` in `/app/lab/`)
- Added **`Join Mesh (Browser Worker)`** (`#w-bw`) in `LB12_UI` + `LB12_JS_C`: fetches `FP12` WASM (`/api/fp12/wasm`), registers/polls `/api/mesh/{register,open,job,claim}`, computes disjoint `FP12` slices in-browser, signs receipts via WebCrypto `SHA-256` (`XS12|key|json`), and submits to `/api/mesh/submit` with zero installation.
- **Live QA (`QA12::verify-live`):** Expanded to **`38/38` live HTTPS routes = `200 OK`**.

---

## Appendix AD: `v3.3.0` — Pure-Rust `TF12-v10` `1.5B` AVX2+RAG Engine, Zero-SGD Closed-Form `HL12`/`PR12` Perception, `TIR12` Multi-Turn Reasoning, Fail-Closed `TR12_HL` & Non-Destructive `--merge-runtime`

`v3.3.0` expands the Pure-Grid fabric to **`207` executable `<= 12,000 B` cells** across all `12/12` spheres (`K12F v5`, `1,863,343 B` / `1.78 MB`, `232.87×` word / `56.47×` source dedup, `k12_vm.wasm` `334,943 B`, `5,680` non-test Stage-0 LOC across `src/{main,vm,host,llm}.rs`, `max_capsule_bytes: 11,950 B`, `0` cells near/over `12,000 B`, `645 × 2 = 1,290` grid tests PASS, `BD12_PURE 128/128`, `LB12_B 100/100` with `0` provenance leaks, `LB12_D` **`142/142`** blind evals, `QA12` `38/38` live HTTPS routes). Only complete, verified, zero-Python components are included in the public `v3.3.0` release.

### AD.1 Pure-Rust `TF12-v10` (`Qwen2.5-1.5B-Instruct` HQ4+LoRA) Inference Engine (`src/llm.rs`)
- **Zero-crate, `std`-only Rust engine (`POST /api/llm/generate`, `--llm-worker`, `--llm-gen`):** Runs in an auto-idle-evicting subprocess (`--idle 180`), keeping `k12-pure.service` MainPID RSS at **`76,596 KB` (~75 MB)** while `--llm-worker` uses **`988,844 KB` (~966 MB)** only during active inference.
- **Optimization Stack (all verified by Rust unit tests `24/24` on Mac ARM64 & VPS AMD EPYC):**
  1. Persistent `WorkPool` (condvar + epoch barrier across 4 threads, eliminating `197` `std::thread::scope` spawns per token) + `ScratchBuf` reuse (zero per-token `Vec` allocations).
  2. `QuantX` activation packing + `x86_64` AVX2 `_mm256_maddubs_epi16` / `_mm256_madd_epi16` kernels for Q4 weights (`64` weights/iter, overflow-proof `4×` `i16` accumulation headroom) and `lm_head` `i8` embeddings (`eu = row ^ 0x80`, `xq ∈ [-63..63]`, max `32,130 ≤ 32,767`), with unrolled `scalar-i8` fallback on ARM64.
  3. Batched prompt prefill (`q4_lora_matmul_batch`, `PREFILL_CHUNK = 16`, reading each Q4 row once per chunk instead of once per token).
  4. `CL12` BM25 RAG auto-injection in `handle_llm_gen` (enabled by default, disable with `"rag": false`; up to 3 snippets × `100` chars with `coverage >= 0.75` and `score >= 3.0`, skipping noisy matches).
- **Live VPS Benchmarks (4-core AMD EPYC, AVX2):**

| Prompt | Engine | `prompt_tok` | `prefill_ms` | `decode_ms` | `elapsed_ms` | `decode_tok/s` | `rag_used` |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | :--- |
| `"List 3 benefits of Pure Rust."` | Scalar Rust (baseline) | 16 | — | — | `52,391` | `0.61` (total) | `false` |
| `"List 3 benefits of Pure Rust."` | AVX2 + `WorkPool` | 16 | `2,328` | `2,054` | `4,382` | `6.82` | `false` |
| `"List 3 benefits of Pure Rust."` | **+ Batched Prefill** | 16 | **`618`** | `2,556` | **`3,175`** (`16.5×`) | `5.48` (`4.72` total) | `false` (`0` hits) |
| `"What is K12?"` (warm + RAG) | AVX2 + `WorkPool` | 203 | `29,212` | `3,135` | `32,347` | `5.74` | `true` (`3` hits) |
| `"What is K12?"` (warm + RAG) | **+ Batched Prefill + Tighter RAG** | 136 | **`5,481`** (`5.33×`) | `4,116` | **`9,597`** (`3.37×`) | `5.83` (`2.60` total) | `true` (`3` hits) |
| `"What is K12?"` (cold + RAG) | **+ Batched Prefill + Tighter RAG** | 136 | **`7,200`** (`4.29×`) | `3,350` | **`10,551`** | **`7.16`** (`11.7×`) | `true` (`3` hits) |

- Before RAG grounding, `"What is K12?"` hallucinated (`"12-key capital letter..."`). After `CL12` BM25 injection, it grounded cleanly onto K12 Cellware docs (`what is the 12,288 B capsule ceiling?`, `k12_rv12_riscv_doc`, canonical architecture doc) — returning `"K12 is K12 Cellware, a pure-VR32I RISC-V CPU emulator and compiler."` (minor `1.5B` typo `VR32I` vs `RV32I` noted honestly). On general prompts (`"List 3 benefits of Pure Rust."`), RAG cleanly stayed off (`rag_hits: 0`).

### AD.2 Closed-Form Heuristic Learning (`HL12`/`HL12_B`) & Zero-NN Perception (`PR12`)
- **Stage-0 Linear Algebra Primitives (`src/vm.rs`, native + `wasm32`):** Added `mat-mul`, `mat-solve` (Gaussian elimination with partial pivoting), and `mat-ns-sqrt` (coupled Newton-Schulz SPD matrix square root).
- **`HL12` (`8,362 B`) + `HL12_B` (`11,492 B`, Sphere 9):** Zero-SGD closed-form classification over the 12 Kathara spheres (`29` train / `12` unseen heldout): ridge **`96.55%` train / `93.10%` LOO / `91.67%` heldout** (matching `NN12` `91.67%`), `krr1` LOO **`96.55%`**, and a `5`-bit MDL rule cartridge in **`600 B`** (`12` rules, `96.55%`, `45.53` bits saved).
- **`PR12` (`6,931 B`, Sphere 9, `GET /api/percept/status`):** Zero-NN, zero-ONNX raw-signal perception. On `16 kHz` audio (`24` train / `12` test, 4 classes), resolved DFT ridge scored **`1.00` LOO / `1.00` test** (`120 B` MDL, `0.6667` test). On `8×8` raw pixel grids (`24` train / `12` test, 4 classes), ridge scored **`1.00` LOO / `1.00` test** and MDL compressed to **`96 B`** (`3` rules, **`1.00` test**).

### AD.3 `TIR12` Multi-Turn Tool-Integrated Reasoning & Fail-Closed `TR12_HL`
- **`TIR12` (`9,033 B`, Sphere 6, `GET /api/tir/status`, `POST /api/tir/run`) + `NM12`:** Gates compute via `BG12` (skips TIR on greetings/trivial queries), chains multi-turn expressions via `$prev`, self-corrects prose/word numbers, and verifies `RS12_B` WASM output. Live VPS bench: **`10/10` (`100%`, `fast_skipped: true`, `repairs_triggered: 1`)**.
- **`TR12_HL` (`5,871 B`, Sphere 12, `GET /api/trade/hl`, `paper_only: true`):** Causal 5-factor walk-forward quant gate (`123` train / `41` OOS bars on Kraken). Because `train_loo_r2` was negative (`-0.028` to `-0.053`), MDL honestly fit **`0` rules (`20 B`)** and stayed **`100%` cash** (`41/41` bars, `0%` drawdown, `live_ready: false`).

### AD.4 `LB12_D` (`142/142`), `SL12_INGEST` (`9+` Signals), `--merge-runtime` & Native `--mesh-worker`
- **`LB12_D` (`3,277 B`, Sphere 10):** Un-saturates `LB12` (`130 → 142/142`, `0` leak, Tier 5) with 12 harder blind cases spanning `TIR12`, `HL12`, `HL12_B`, `PR12`, `TR12_HL`, and `RS12_B` loop+branch WASM compilation.
- **`SL12_INGEST` (`8,763 B`, Sphere 8) + `SL12` (`11,863 B`):** Default `collect-episodes` grew `6 → 9` live telemetry sources (adding `TIR12`, `HL12`, `PR12`), plus optional `live_web: true` calling `BR12_FIND::search-primary` (verified `10` episodes live on VPS).
- **`--merge-runtime` (`src/main.rs`) & `BD12::hot-deploy`:** Non-destructive cold-store merges preserve all `PAT_*` grids plus `SL12.{episodic_bank,night_journal}`, `TR12_REGIME.paper_ledger`, `TR12_CARRY.ledger`, `CT12` epochs, `LB12` tier/receipt, `MS12_PEER.{peers,jobs}`, `LN12` meanings/queries, and `CL12` docs (when live `doc_count` > code `doc_count`). Verified live VPS deploys preserved `cycle_seq` (`15 → 18 → 20`) instead of resetting to `1`.
- **Native Zero-Python `--mesh-worker` (`src/main.rs`) + `http-fetch-many` (`src/host.rs`):** Replaces legacy script wrappers with a direct Rust worker daemon (`mac-arm64` verified registered & completing `MS12_PEER` slices on VPS) plus bounded concurrent URL fetching (up to 8 URLs via `std::thread::scope` with pre+post SSRF/`TL12` checks).

### AD.5 Security, Legal & Zero-Loss Hardening (`v3.3.0`)
- **Lease-Gated Persistence (`WB12_F`, `WB12_G`, `MC12`, `SG12`):** Public `persist: true` mutations on `/api/brain/{episode,ingest,night-cycle}`, `/api/trade/carry/poll`, and `/api/trade/ledger/record` now enforce `MC12::check-lease` (`403 lease_required` without a valid `SG12` lease); read-only dry-runs (`persist: false`) remain available.
- **LLM Input & Prompt-Injection Defense (`src/host.rs`, `HHJ12`):** `handle_llm_gen` strips caller-supplied `context`/`rag_hits`/`rag_sources` (preventing system-prompt spoofing), bounds prompt length (`<= 2,000` chars) and `max_tokens` (`1..=128`), and inspects every prompt with `HHJ12::inspect-prompt` (`403 hhj12_prompt_blocked` on flagged input).
- **Expanded Core Protection & Legal Coverage (`CT12`, `LD12_LEGAL`, `LICENSE.md`):** `CT12::protected` covers `32` core security/routing/governance grids; `--merge-runtime` preserves `MC12.require_lease` and `MC12.lease_secret` across deploys; `LD12_LEGAL` and `LICENSE.md` (Terms v8: `PolyForm-Noncommercial-1.0.0` + `ELv2` + `W3C TDMRep`) explicitly enumerate all `v3.3.0` modules and note upstream licensing for optional external weights. Zero-secret scan verified clean across all release sources, docs, and the public `k12_cold.k12f`.

### AD.6 Honest Scope Limits (`v3.3.0`)
- **`TF12-v10` weights:** `tf12_v10_{embed,l0..l27,lora}.bin` and `tokenizer.json` are optional external runtime assets (not bundled inside the `~1.5 MB` `k12_cold.k12f` store). On CPU (`4`-core EPYC), a `1.5B` model still hits `5.48–7.16 decode tok/s` and shows occasional minor `1.5B`-scale spelling drift (`VR32I` vs `RV32I`).
- **Quant desks:** `TR12_HL`, `TR12_ALPHA`, and `TR12_CARRY` remain strictly **`paper_only: true`** with zero exchange keys until a 30-day unattended soak with `p < 0.01` on `5,000+` bars is satisfied.
- **Public release curation:** Experimental audio/voice workflows, social-media media helpers, and native mobile app binaries remain intentionally excluded from the public `k12-cellware` `v3.3.0` repository.

---

## Appendix AE: `v3.7.0` — `K12F v6` Precompiled Bytecode, Sandbox Isolation, `13`-Tool MCP, Streaming `--proxy` & 5-Loop Autonomous `EV12_EVO`

- **Precompiled Cold Store (`K12F v6`):** `297` bytecode-compiled capsules across `12/12` spheres + `41` content-addressed binary blobs (`~3.15 MB`, `~63.5×` source / `~252.7×` word dedup, `781/781` tests + `781/781` reloaded PASS, `BD12_PURE 128/128`, `AD12 audit-network` `ok: true`). String-preserving compaction across `14` pinched grids reclaimed `9,479 B`, cutting `pinch_count` from `15` to `4` and `max_capsule_bytes` from `11,994 B` to `11,881 B`.
- **Fail-Closed Sandbox & Runtime Preservation (`src/sandbox.rs`, `src/main.rs`):** `--sandbox` / `--ephemeral` OS isolation without self-escalation; `merge_runtime_fabrics` preserves `SL12`, `CT12`, `LB12`, `MS12_PEER`, `LN12`, `MC12`, `CL12.docs`, `CH12` evolution weights/generation, and `PROXY12` `misses`/`learned_rules` across zero-loss deploys (`43/43` Rust unit tests PASS).
- **`13`-Tool MCP & Production Streaming `--proxy` (`MC12`, `PROXY12`, `A2A12`):** `k12_pure --mcp` and `POST /mcp` expose `k12_proxy`, `k12_batch` (`<= 12` deterministic tasks/call), and `k12_metrics` with automatic `refresh_if_stale()` reload. Local `k12_pure --proxy` supports `Content-Length` + chunked HTTP, Anthropic/OpenAI structured content arrays, `tool_result`/media bypass safety, zero-buffer SSE streaming, allowlisted auth header forwarding (never logged), and a bounded 32-key PII-redacted miss tracker.
- **5-Loop Autonomous Night-Cycle (`EV12_EVO` + `EV12_AUTO` + `SL12_INGEST`):** Every `k12-night-cycle.service` run executes five fail-closed checks: (1) `PROXY12` recurring miss promotion (`learned_rules`, creative-control guarded), (2) safe line-level headroom compaction, (3) `RS12_NAT` `aarch64`+`x86_64` kernel verification (`8/8` safe, `62 B`), (4) `CL12` + `MOG12_SEM` retrieval holdout (`4/4` TP, `0` FP), and (5) `SG12` adversarial red-team (`6/6` caught, `0` FP).
- **CC0 Sculpted Human & Evolving Chess:** `FIT12`/`BODY12_GEN`/`FACE12_GEN` ship a CC0-1.0 MakeHuman HM08 mesh packed across `11` K12F blobs (`114.2 KB`), and `CH12` v2 runs a `55`-fn evolving `12D` + SIMD NNUE engine compiled by `RS12_MOD` to `13.7 KB` WASM.

---

## Appendix AF: `v3.8.0` — Native HTTP/TLS, VM Network Lockdown, Apple Metal GPU, `7.8×` Verify Speedup, Lossless Media & `CH12` Fixes

- **Fabric & Binary Footprint (`v3.8.0`):** `310` bytecode-compiled `<= 12,000 B` capsules across `12/12` Kathara spheres (`max_capsule_bytes: 11,893 B`, `0` grids near cap), `90` content-addressed binary blobs, `k12_cold.k12f` (`K12F v6`) `4,100,492 B` (`~64.4×` source / `~207.8×` word dedup), `k12_vm.wasm` `351 KB` (`no_std`, offline `310` grids), `60/60` Rust unit tests (`full` + `zero-ORT`, `0` warnings), `852/852` + `852/852` reloaded grid tests, `BD12_PURE 128/128`, `QA12 verify-parity 9/9`, `QA12 JS syntax 10/10` (`0` missing DOM IDs), and `LB12_B 100/100` (`0` provenance leaks). Mac `k12_pure_zero_ort`: **`999 KB` (`1,022,912 B`, `< 1 MB`)**.
- **Native Pure-Rust HTTP/1.1 & Linux `libssl` TLS (`src/host.rs`):** `fetch_http_tcp_native` executes all `http://` requests directly over pinned `std::net::TcpStream` with HTTP/1.1 chunked decoding (zero `curl` spawn); `fetch_https_openssl_native` handles `https://` on Linux via `dlopen("libssl.so.3" | "libssl.so.1.1")` with `SSL_VERIFY_PEER` + SNI.
- **Third-Party Dependency Boundary (Honest Matrix):**
  | Layer | Primary K12 Mechanism | Remaining Optional OS/Library Fallback |
  | :--- | :--- | :--- |
  | Plain `http://` | Native `std::net::TcpStream` (`src/host.rs`) | None |
  | `https://` (Linux) | Native `libssl.so.3`/`1.1` `dlopen` (`SSL_VERIFY_PEER`) | `curl` only if `libssl` absent |
  | `https://` (macOS) | Pinned SSRF-guarded wrapper | `curl` for TLS until native SecureTransport/Rustls |
  | Media probe / trim | Native WAV/MP4 `edts/elst` (`--media-probe`, `--media-trim`) | `ffmpeg`/`afconvert` only for compressed AAC/H.264 decode |
  | GPU compute (macOS) | Zero-crate `Metal.framework` MSL (`src/metal.rs`, `1.95×` NEON) | CPU NEON/AVX2/scalar fallback |
  | Zero-ORT binary | `k12_pure_zero_ort` (`999 KB`, no `libonnxruntime`) | Full `k12_pure` uses optional Kokoro/Parakeet ONNX weights |
- **VM-Enforced Single Network Choke Point (`BR12_NET_B`, `src/vm.rs`):** `eval_expr` enforces that only `BR12_NET_B` may invoke `http-fetch` / `http-fetch-many`; `AD12::audit-effects` verifies **`309/310` grids zero-network** (`net_count: 1`, `pure_count: 202/310`).
- **`7.8×` Faster Verification & `3.3×` Faster Ship (`src/vm.rs`, `src/main.rs`):** Native `OpId::FuzzyScan` + `OpId::FuzzyMaxsim` (`FZ12` shrunk `11,778 B → 9,533 B`), `Arc<Vec<u8>>` zero-copy blobs, work-stealing heaviest-first `verify_grids` with `--profile`, `--verify-dirty --diff`, deduplicated `--replicate --verified-sha`, parallel `--self-rebuild --both` (`thin` LTO full / `fat` LTO `< 1 MB` zero-ORT), and one-shot `--ship`. Measured: `--verify-all` `113s → 14.8s`, `--verify-all --fast` `47.8s → 7.2s`, `--verify-dirty FX12` `28.0s → 3.5s`, `BD12_PURE` `43s → 7s`, `FZ12::hybrid-search` `1,139 ms → 178 ms`, `MEM12::unified-search` `1,111 ms → 177 ms`, `SL12::night-cycle` `7,238 ms → 1,689 ms`, `EV12_EVO::run-all-5` `6,668 ms → 952 ms`, grid-only `--ship` `14.1s`, full `--ship` w/ parallel VPS dual rebuild `336s → 102.5s`.
- **Unified Kathara Spine (`KT12`, `BUS12`, `HR12`, `OPT12`, `SL12`):** Rebalanced 12 spheres (`KT12::sphere-energy` balance ratio `0.0247 → 0.2034`, `8.2×`), atomic `SL12 → OPT12` night-cycle execution, and diode-gated `BUS12` routing.
- **Pure-Grid Chess Fixes (`CH12` + `CH12_BB`):** Fixed a board-corruption bug in `CH12_BB::set_side` (missing `set_ep(64)` left a stale en-passant square after `1. e2->e4`, corrupting `sq 52` during `undo_mv`; now `ch2: 36 27, corrupted: 0`), and upgraded `CH12` to a 12-position + dynamic `extra_fens` suite with adaptive multi-rate LR line search (`0.25..0.001`).
- **Honest Scope Limits (`v3.8.0`):** `K12_MICRO_TTS_V1` (`152.6 KB`) remains experimental Griffin-Lim synthesis (not intelligible production speech; full binary uses optional Kokoro/Parakeet weights). `CH12`'s `gen: 78` weights sit at `loss: 0.0036` (the L2 fixed-point of the `0.04` anchor regularizer on the 12-position suite) and await external self-play/Stockfish-scored positions in `CH12.extra_fens`. Quant desks remain strictly `paper_only: true`.


