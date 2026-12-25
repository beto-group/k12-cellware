# Releasing `k12-pure`

`k12-pure` is a standalone zero-dependency Rust VM (`src/main.rs`) plus a live `K12F v2` binary cold store (`k12_cold.k12f`). No external crates, no Python runtime, and no model weights are required.

## Pre-Release Gate (100% Zero-Python)
```bash
./verify_release.sh
```
Must exit `0` and print `RELEASE_GATE=PASS (100% ZERO-PYTHON)`. It verifies:
1. Canonical `--verify-all ./k12_cold.k12f` (`0` failed, `0` reloaded failures, every capsule `<= 12,288 B`).
2. `MT12:headroom-report 12000` (`0` near hard cap) + `AD12:audit-all` (all `12` spheres covered).
3. `BM12:run-suite` (`52/52`, covering 30-math suite, `AE12`, `NL12_B/D`, `SP12`, `SG12`, `LG12`, `BR12`, `CZ12`, `TK12`, `MC12`).
4. Safety (`EV12:distill-llm` leak rejection), cross-grid contract check (`MT12:check-contracts`), atomic test rollback, **and `SG12:verify-lease` capability gating** on a temp copy.
5. `CL12` BM25 recall + `SY12_B:synth-pipe` dynamic synthesis + `SP12:distill-program`.
6. Native `--mcp` JSON-RPC 2.0 smoke test (`4/4`).

## Cross-Platform Release Builds
Build each target with standard `cargo` (zero external dependencies):
```bash
# macOS Apple Silicon (verified)
cargo build --release --target aarch64-apple-darwin

# Linux x86_64
cargo build --release --target x86_64-unknown-linux-gnu

# Linux ARM64
cargo build --release --target aarch64-unknown-linux-gnu
```
Bundle only: `target/<triple>/release/k12_pure`, `k12_cold.k12f`, `README.md`, `LICENSE`, `RELEASING.md`, and `verify_release.sh`, then generate and verify SHA-256 checksums:
```bash
shasum -a 256 k12-pure-vX.Y-<os>-<arch>.tar.gz > k12-pure-vX.Y-<os>-<arch>.tar.gz.sha256
shasum -a 256 -c k12-pure-vX.Y-<os>-<arch>.tar.gz.sha256
```

## Enabling Capability Leases for Remote / Untrusted `--serve` or `--mcp`
Local stdio runs in `local_trusted` mode by default (`MC12.require_lease = false`). Before exposing `--serve` to untrusted callers, enable signed expiring `SG12` leases (`scope >= 7` required for all mutating actions):
```bash
./target/release/k12_pure --call MC12 set-lease-mode true "<your-secret>" --cold ./k12_cold.k12f
./target/release/k12_pure --call SG12 issue-lease "<your-secret>" 9 3600 --cold ./k12_cold.k12f
```
Pass the returned lease JSON object as `"lease"` inside `k12_control` tool calls.

## Extracting as a Standalone Repo
Copy `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `k12_cold.k12f`, `README.md`, `RELEASING.md`, `LICENSE`, and `verify_release.sh` into a fresh repository — zero paths outside `k12_pure/` are required at build or runtime.
