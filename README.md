# K12 Pure (`k12-pure` v0.3)

A standalone, zero-dependency, self-modifying Pure-Grid engine where every domain capability, router, synthesizer, program index, mesh sync protocol, WAT compiler, safety guard, neural network, and MCP server runs as an executable **`<= 12,288 B` S-expression grid capsule** stored inside a single deduplicated binary cold store (`k12_cold.k12f`, `K12F v2`).

## Footprint (Measured)
- **Runtime binary:** `target/release/k12_pure` — **`703 KB`** (`src/main.rs`, `1,774` lines `std`-only Rust VM + `K12F v2` codec; `0` external crates)
- **Live cold store:** `k12_cold.k12f` — **`838 KB`** (`858,228 B`, `43` executable grids across all `12` Spheres, `0` `.k12g` files, `0` `*_grid.rs` files)
- **Zero external LLM weights, zero Python runtime** (`verify_release.sh` has `0` Python calls)
- **Scale test (`CL12` compacted postings):** **`1,009` docs = `1.67 MB`** (**`943 B/doc`**, ingested `900` docs in **`1s`** natively, exact BM25 top-1 precision preserved)

## Verified Live State
- **Capsule integrity (`--verify-all`):** `ok: true`, **`43` grids**, **`249/249` passed**, **`249/249` reloaded**, `0` failed, `max_capsule_bytes: 11,541` (`747 B` headroom under `12,288 B`, `0` grids over `12,000 B`)
- **Deduplication (`K12F v2`):** source lexicon **`28.7x`+**, word lexicon **`256x`+**; `CL12:postings` compacted **`128,113 B -> 27,899 B` (`4.59x`)** via integer `doc_ids`, `TK12:bigrams` deduped + capped at `8` edges/word
- **New in `v0.3`:**
  - `PL12` — **Executable Program Index & Retrieval-and-Execute** (`10` verified programs across spheres indexed in `CL12` BM25; `run-best` executes matches and cleanly abstains on unknown domains)
  - `MN12` — **Signed Zero-Trust Grid-Sync / Mesh Protocol** (`manifest`, `diff-manifest`, `export-bundle`, `verify-bundle`, `import-bundle` enforcing `SHA-256` + `SG12` lease + `MT12:check-contracts` + incoming tests + `BM12` regression check with atomic rollback)
  - `WA12` — **Pure-Grid S-Expression → WebAssembly Text (`.wat`) Compiler** (`compile-fn`, `compile-sexp` emitting stack-machine `f64` WAT modules)
  - [LAUNCH.md](LAUNCH.md) — MCP client config, 2-node mesh sync, `PL12`, `WA12`, and remote deployment checklist
- **Core Self-Governance & Security:**
  - `SP12` — English → S-expression Math IR compiler, safe evaluator, and `distill-program`
  - `SG12` + `MC12` — signed capability-lease gating (`require_lease` toggle, `scope >= 7` for mutating actions; see [RELEASING.md](RELEASING.md))
  - `MT12` + `MT12_B` — pure-grid self-analyzer (`list-grids`, `get-src`, `analyze-grid`, `analyze-fn`, `headroom-report`, `state-report`), `check-contracts`, mitosis (`split-grid`, `auto-mitosis`), and structural editing (`set-fn`, `rm-fn`, `add-test`)
  - `EV12` + `EV12_B` — live patching/upgrading with contract checks, runtime `grid-data` preservation, auto-mitosis guard, DeltaNet flood guard, and `dev.beto.group` leak rejection
  - `SY12` + `SY12_B` — typed synthesis, dynamic op registry + compositional `synth-pipe`, contract-checked `mutate-and-keep` / `evolve-on-bm12`
  - `BM12` — permanent live cross-grid + `PL12` + `WA12` + `SP12` + 30-math regression suite (**`57/57 = 100%`**)
  - `NL12_D` — dimensional unit-graph & `N`-quantity rate/fraction solver
  - `TH12` — hybrid `CL12:BM25 + NN12` sphere fusion
  - `LN12` — gap clustering, strictly monotonic `NN12` replay, true `bigram_keys` delta gating, gap-to-`SY12` synthesis

## Benchmarks (Honest Breakdown)
- **Zero-Python `verify_release.sh`:** **`RELEASE_GATE=PASS`** (`0` Python calls)
- **`BM12` live suite:** **`57/57 (100.0%)`**
- **`openai/gsm8k` dev (`0..50`):** **`10/50 (20.0%)`**, `attempted=10`, `wrong=0`, **`precision=100.0%`**
- **`openai/gsm8k` val (`50..100`):** **`2/50 (4.0%)`**, `attempted=2`, `wrong=0`, **`precision=100.0%`** (down from `1` wrong)
- **`openai/gsm8k` (`100..200`, prev-blind):** **`3/100 (3.0%)`**, `attempted=7`, `wrong=4`, **`precision=42.9%`** (down from `11` wrong)
- **`openai/gsm8k` (`200..300`, prev-blind):** **`2/100 (2.0%)`**, `attempted=6`, `wrong=4`, **`precision=33.3%`** (down from `12` wrong)
- **Strictly blind `openai/gsm8k` (`300..400`, never seen during rule writing):** **`0/100 (0.0%)`**, `attempted=8`, `wrong=8`, **`precision=0.0%`** — honest baseline confirming symbolic templates do not generalize to novel word-problem phrasings yet.

> **Release Scope Note (`v0.1`):** K12 Pure is ready as a **self-evolving pure-grid runtime, MCP tool server, and typed synthesizer**. It is **not** a general-purpose LLM replacement yet: novel multi-step word problems have high abstention/low recall on unseen GSM8K splits, `NN12`'s `900`-param MLP is tuned for compact 12-sphere routing (not open-domain semantics), and `--serve` is intended for local/trusted use.

## Quickstart
```bash
# Verify every grid <= 12,288 B, run all 216 tests + reload check
./target/release/k12_pure --verify-all ./k12_cold.k12f

# Run full release gate (verify-all, headroom, safety, rollback, SY12, BM25, MCP, 30-suite)
./verify_release.sh

# Chat / math / commands
./target/release/k12_pure --chat "If 2x + y = 10 and x - y = 2, find x and y" --cold ./k12_cold.k12f

# Grid-native self-analysis (zero external tools)
./target/release/k12_pure --call MT12 list-grids --cold ./k12_cold.k12f
./target/release/k12_pure --call MT12 headroom-report 10500 --cold ./k12_cold.k12f

# Start MCP JSON-RPC server over stdio
./target/release/k12_pure --mcp ./k12_cold.k12f

# Start local HTTP server
./target/release/k12_pure --serve 8092 ./k12_cold.k12f
```

## License
Apache-2.0 — see [LICENSE](LICENSE).
