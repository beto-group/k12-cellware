# Security Policy (`K12 Cellware v3.3.1+`)

K12 Cellware follows a **fail-closed by default** security model for every public release (`k12_cold.k12f`) and Stage-0 binary (`src/*.rs`).

## Capability Leases (Fail-Closed by Default)

- **`MC12.require_lease` defaults to `true`** in both newly compiled grids and `--pack-public` sanitized cold stores.
- **No hardcoded fallback secret:** if `MC12.lease_secret` is unset or empty, every mutating action fails closed with `{"ok":false,"error":"lease_secret_unconfigured"}`.
- **Minting and verifying leases (`SG12`):**
  ```bash
  ./target/release/k12_pure --call MC12 set-lease-mode true "<your-strong-secret>" --cold ./k12_cold.k12f
  ./target/release/k12_pure --call SG12 issue-lease "<your-strong-secret>" 9 3600 --cold ./k12_cold.k12f
  ```
- **Local trusted development override (explicit opt-in only):**
  Pass `--unsafe-no-lease` (or set `K12_UNSAFE_NO_LEASE=1`) with `--mcp` or `--serve`. This disables `MC12.require_lease` **in memory only** (never written to disk) and prints a warning to `stderr`.

## Gated Mutation Surfaces

### MCP (`--mcp` / `POST /mcp`)
- `k12_evolve`, `k12_distill`, and all mutating actions in `k12_control` (`grid_define`, `patch_grid`, `edit_grid`, `set_fn`, `rm_fn`, `evolve_tick`, `achieve`, `grid_call`, `neural_train`, `teach_talk`, `teach_style`, `set_voice`, `correct`, `study_cycle`, `log_gap`, `voice_write`, `mesh_import`, `set_lease_mode`, etc.) pass through `MC12::check-lease` and fail closed with `lease_secret_unconfigured` / `lease_required` / `invalid_lease`.
- Read-only tools (`k12_query`, `k12_code_search`, `k12_ranking`, `k12_telemetry`, `k12_provenance`, `solve_ir`, `think`, `audit`) remain available without a lease.

### HTTP (`--serve` / `WB12` / `WB12_F` / `API12_V1` / `VP12`)
Lease-gated when `MC12.require_lease` is `true`:
- `POST /api/grid/call`, `/api/grid/define`, `/api/grid/edit`, `/api/grid/achieve`
- `POST /api/mesh/register`, `/api/mesh/job`, `/api/mesh/submit`, `/api/mesh/import`
- `POST /api/studio/generations` (when `persist: true`; `persist: false` returns ephemeral in-memory previews)
- `POST /api/voice/profiles`, `POST /api/voice/profiles/delete`
- `POST /api/brain/night-cycle`, `/api/brain/episode`, `/api/brain/ingest` (when `persist: true`)
- `POST /api/trade/carry/poll` (`persist: true`), `POST /api/trade/ledger/record`, `POST /api/pay/set-address`

## Network Filtering, SSRF & Media Proxy Hardening

- **Per-hop redirect validation (`src/host.rs`):** `curl_fetch_checked` follows redirects manually (max 5 hops, **no `curl -L`**), validating scheme (`http`/`https`), DNS resolution (`ToSocketAddrs`), private/internal IP blocks, and grid domain policy on every hop before connecting.
- **Blocked IP ranges:** loopback (`127.0.0.0/8`, `::1`, unless `allow_local=true`), RFC1918 (`10/8`, `172.16/12`, `192.168/16`), link-local / cloud metadata (`169.254.0.0/16`, `fe80::/10`, `metadata.google.internal`), CGNAT (`100.64.0.0/10`), IPv6 ULA (`fc00::/7`), IPv4-mapped IPv6 (`::ffff:...`), unspecified (`0.0.0.0`, `::`), and multicast.
- **DNS rebinding defense:** resolved safe IP is pinned via `curl --resolve <host>:<port>:<ip>` for every hop.
- **Sandboxed page proxy:** `handle_page_proxy` sets `Content-Security-Policy: sandbox allow-scripts allow-forms;`.
- **Bounded HTTP ingress & backpressure:** `8 KB` max header line, `64 KB` max total headers, and `503 Service Unavailable` (`Retry-After: 2`) when all 32 worker threads are busy.
- **Media decoding (`src/voice.rs`):** `ffmpeg` runs with `-protocol_whitelist http,https,tcp,tls,crypto` before `-i` and ZIP central-directory entries are bounds-checked before slicing.

## Recommended Isolated Evaluation (e.g., vs Hermes / Local Qwen)

1. Run inside an unprivileged container or temp directory with only `k12_pure` and `k12_cold.k12f`.
2. Verify determinism and integrity: `./k12_pure --verify-all ./k12_cold.k12f`
3. Attach read-only MCP (fail-closed by default): `./k12_pure --mcp ./k12_cold.k12f`
4. Keep `--unsafe-no-lease` strictly off any network-exposed interface.

## Reporting a Vulnerability

Please report security issues privately via `https://k12.beto.group/.well-known/security.txt` or directly to BETO.GROUP LLC.
