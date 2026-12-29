# Security Policy (`K12 Cellware v3.7.0+`)

K12 Cellware follows a **kernel-sandboxable, fail-closed by default** security model. You do **not** need Docker or a multi-GB VM to evaluate K12 safely on your machine.

## 3-Tier Trust Ladder (Human Operator Only — No Self-Escalation)

| Tier | Command | Boundary |
|---|---|---|
| **Tier 0 — Zero Native Binary** | Browser / Node running `k12_vm.wasm` (`325 KB`) | Wasm sandbox with **1 host import** (`k12_host_now_secs`): zero disk, zero network, zero syscalls. |
| **Tier 1 — Built-In Kernel `--sandbox` (Recommended First Run)** | `k12_pure --try ./k12_cold.k12f`<br>`k12_pure --sandbox --mcp ./k12_cold.k12f`<br>`k12_pure --sandbox --serve 8092 ./k12_cold.k12f` | One-way OS kernel lockdown **after** loading `k12_cold.k12f` into RAM: **macOS Seatbelt** (`sandbox_init`) or **Linux Landlock LSM + seccomp-bpf** + `RLIMIT_CORE=0`/`RLIMIT_NOFILE<=256`. Zero FS read/write, zero `execve`, zero outbound sockets, ephemeral RAM-only state. |
| **Tier 2 — Full Permissions (Fail-Closed Leases)** | Restart without `--sandbox` after setting `MC12` secret | Host-mediated I/O gated by `MC12` capability leases, per-hop SSRF/anti-rebinding checks, and `SG12_NOCA` exact-call approvals. |

### Why K12 Cannot Escape or Self-Escalate Out of `--sandbox`
- `src/sandbox.rs` uses **one-way atomic latches** — there is no RPC, opcode, MCP tool, or CLI flag that disables an active sandbox.
- On **macOS**, `sandbox_init` installs an irreversible Seatbelt `(deny default)` profile (only self-info/self-signal/sysctl/mach-lookup, plus optional `localhost:*` inbound bind for `--serve`).
- On **Linux**, `prctl(PR_SET_NO_NEW_PRIVS)` + Landlock ABI v1 (zero path rules) + `seccomp-bpf` (`execve`, `execveat`, `socket`, `connect`, `ptrace`, `mount`, `chroot`, `bpf` return `EPERM`) irreversibly confine the process.
- On **Windows**, `windows-jobobject` (`CreateJobObjectW` + `SetInformationJobObject` with `ActiveProcessLimit = 1` + `KILL_ON_JOB_CLOSE`) blocks all child process spawns at the kernel level while Stage-0 latches keep disk writes and outbound fetches disabled (honest scope: `fs_read_blocked`/`fs_write_blocked` are reported `false` on Windows Job Objects; use WSL2 or `k12_vm.wasm` for full FS lockdown).
- Verify actively on any machine:
  ```bash
  ./k12_pure --sandbox-self-test
  # -> {"ok":true,"backend":"macos-seatbelt"|"linux-landlock+seccomp","fs_read_blocked":true,"fs_write_blocked":true,"exec_blocked":true,"net_blocked":true,"compute_threads_ok":true,"ephemeral":true,"self_escalation_possible":false}
  ```
- Live servers expose kernel-truth status (intercepted in Stage-0 Rust before any grid runs) at `GET /api/security/sandbox`.

### Human-Only Graduation from Sandbox → Full Permissions
1. Stop the sandboxed process (`Ctrl+C`).
2. Configure a strong capability-lease secret:
   ```bash
   ./k12_pure --call MC12 set-lease-mode true "<your-strong-secret>" --cold ./k12_cold.k12f
   ```
3. Restart **without** `--sandbox`:
   ```bash
   ./k12_pure --mcp ./k12_cold.k12f          # or --serve 8092 ./k12_cold.k12f
   ```
4. Mint scoped leases when authorized mutations are needed:
   ```bash
   ./k12_pure --call SG12 issue-lease "<your-strong-secret>" 9 3600 --cold ./k12_cold.k12f
   ```
Print this checklist anytime with `./k12_pure --promote-guide`.

---

## Capability Leases (Fail-Closed by Default)

- **`MC12.require_lease` defaults to `true`** in both newly compiled grids and `--pack-public` sanitized cold stores.
- **No hardcoded fallback secret:** if `MC12.lease_secret` is unset or empty, every mutating action fails closed with `{"ok":false,"error":"lease_secret_unconfigured"}`.
- **Local trusted development override (explicit opt-in only):**
  Pass `--unsafe-no-lease` (or set `K12_UNSAFE_NO_LEASE=1`) with `--mcp` or `--serve` (e.g., `--sandbox --mcp --unsafe-no-lease ./k12_cold.k12f` to safely test mutations purely in RAM). This disables `MC12.require_lease` **in memory only** (never written to disk) and prints a warning to `stderr`.

## Gated Mutation Surfaces

### MCP (`--mcp` / `POST /mcp`)
- `k12_evolve`, `k12_distill`, and all mutating actions in `k12_control` (`grid_define`, `patch_grid`, `edit_grid`, `set_fn`, `rm_fn`, `evolve_tick`, `achieve`, `grid_call`, `neural_train`, `teach_talk`, `teach_style`, `set_voice`, `correct`, `study_cycle`, `log_gap`, `voice_write`, `mesh_import`, `set_lease_mode`, etc.) pass through `MC12::check-lease` and fail closed with `lease_secret_unconfigured` / `lease_required` / `invalid_lease`.
- Read-only tools (`k12_query`, `k12_code_search`, `k12_ranking`, `k12_telemetry`, `k12_provenance`, `solve_ir`, `think`, `audit`) remain available without a lease.

### HTTP (`--serve` / `WB12` / `WB12_F` / `API12_V1` / `VP12`)
Lease-gated when `MC12.require_lease` is `true`:
- `POST /api/grid/call`, `/api/grid/define`, `/api/grid/edit`, `/api/grid/achieve`
- `POST /api/mesh/register`, `/api/mesh/job`, `/api/mesh/submit`, `/api/mesh/import`
- `POST /api/studio/generations` (when `persist: true`; `persist: false` returns ephemeral in-memory previews)
- `POST /api/fly12/distill` (fail-closed `403 lease_required` without valid lease; read-only `/api/fly12/refute`, `/api/fly12/status`, `/api/arena/bench`, `/api/cu12/spec`, `/api/fw/triage`, `/api/rs12/native` reject syscall/privileged opcodes and never mutate state)
- `POST /api/forge12/build` (fail-closed `403 lease_required` without valid lease; read-only `/api/k12fmt/spec`, `/api/k12fmt/classify`, `/api/gen12/manifest` never mutate state; universal `.k12` files verify SHA-256 before unpacking or loading)
- `POST /api/mesh/k12/announce` (fail-closed `403 lease_required` without valid lease; read-only `/api/mesh/k12/status`, `/api/mesh/k12/delta`, `/api/proxy/stats`, `/api/proxy/intercept`, `/app/k12/` never mutate state; native W^X JIT `--jit-exec` enforces zero syscalls, requires `ret` termination, and is **hard-disabled** when `--sandbox` is active)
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

## Reporting a Vulnerability

Please report security issues privately via `https://k12.beto.group/.well-known/security.txt` or directly to BETO.GROUP LLC.
