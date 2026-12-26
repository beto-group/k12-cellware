# K12 Cellware Node — Agent Playbook (Zero Disk Wipe)

Turn any spare Mac, Linux mini-PC, Raspberry Pi 4/5, or dev workstation into a headless, self-verifying **K12 Pure-Grid Agent Node** in ~10 seconds — **zero OS reinstall, zero disk wipe, zero Docker, zero Python, zero sudo**.

Unlike cloud-init OS flashers that erase a 128 GB disk and hand agents passwordless root, K12 Node drops a single static binary (~1.5 MB) + one deduplicated cold store (`k12_cold.k12f`, ~2.8 MB) into `~/.k12-node/` with lease-gated mutation (`SG12`/`MC12`), atomic self-test rollback, and offline WASM/RISC-V/Compiler/Recall execution.

## Instructions for Coding Agents (Claude Code, Codex, Cursor, Antigravity)

Run these steps in order and report the verified output to the user:

### 1. Detect OS & Architecture
```bash
OS=$(uname -s); ARCH=$(uname -m)
case "$OS/$ARCH" in
  Darwin/arm64)  ASSET="k12-cellware-macos-arm64" ;;
  Linux/x86_64)  ASSET="k12-cellware-linux-x86_64" ;;
  Linux/aarch64|Linux/arm64) ASSET="k12-cellware-linux-arm64" ;;
  *) echo "Unsupported target: $OS/$ARCH (build from source with bare rustc)"; exit 1 ;;
esac
echo "Selected asset: $ASSET"
```

### 2. Install Binary + Cold Store (User Space, Zero Sudo)
```bash
mkdir -p "$HOME/.k12-node" && cd "$HOME/.k12-node"
curl -fsSLO "https://github.com/beto-group/k12-cellware/releases/latest/download/$ASSET"
curl -fsSLO "https://github.com/beto-group/k12-cellware/releases/latest/download/${ASSET}.sha256"
curl -fsSLO "https://raw.githubusercontent.com/beto-group/k12-cellware/main/k12_cold.k12f"
chmod +x "$ASSET" && ln -sf "$ASSET" k12-cellware
(shasum -a 256 -c "${ASSET}.sha256" || sha256sum -c "${ASSET}.sha256")
```

### 3. Verify Fabric Integrity & Provenance
```bash
./k12-cellware --verify-all ./k12_cold.k12f
./k12-cellware --call BD12 verify-pure --cold ./k12_cold.k12f
./k12-cellware --call ND12 node-status --cold ./k12_cold.k12f
```
Confirm `ok: true`, `failed: 0`, and `BD12_PURE` `passed: 17`.

### 4. Wire Local MCP Automatically (Pick Installed Clients)
- **Claude Code:**
  `claude mcp add k12-cellware -- "$HOME/.k12-node/k12-cellware" --mcp "$HOME/.k12-node/k12_cold.k12f"`
- **Codex:**
  `codex mcp add k12-cellware -- "$HOME/.k12-node/k12-cellware" --mcp "$HOME/.k12-node/k12_cold.k12f"`
- **Cursor / Antigravity (`mcp.json`):**
  `{"mcpServers":{"k12-cellware":{"command":"$HOME/.k12-node/k12-cellware","args":["--mcp","$HOME/.k12-node/k12_cold.k12f"]}}}`

### 5. Optional: Persistent Headless Fleet Node (LAN / SSH, Zero Sudo)
- **Linux (`systemd --user`):**
  ```bash
  mkdir -p ~/.config/systemd/user
  cat > ~/.config/systemd/user/k12-node.service <<UNIT
  [Unit]
  Description=K12 Cellware Pure-Grid Node
  After=network.target
  [Service]
  ExecStart=%h/.k12-node/k12-cellware --serve 8092 %h/.k12-node/k12_cold.k12f
  Restart=always
  RestartSec=2
  [Install]
  WantedBy=default.target
  UNIT
  systemctl --user daemon-reload && systemctl --user enable --now k12-node
  ```
- **macOS (`LaunchAgent`):**
  ```bash
  cat > ~/Library/LaunchAgents/group.beto.k12-node.plist <<PLIST
  <?xml version="1.0" encoding="UTF-8"?>
  <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
  <plist version="1.0"><dict>
    <key>Label</key><string>group.beto.k12-node</string>
    <key>ProgramArguments</key><array>
      <string>$HOME/.k12-node/k12-cellware</string>
      <string>--serve</string><string>8092</string>
      <string>$HOME/.k12-node/k12_cold.k12f</string>
    </array>
    <key>RunAtLoad</key><true/><key>KeepAlive</key><true/>
  </dict></plist>
  PLIST
  launchctl load -w ~/Library/LaunchAgents/group.beto.k12-node.plist
  ```

### 6. Verify Live Node Endpoints
```bash
curl -fsS http://127.0.0.1:8092/api/node/status
```
Remote agents on your LAN/SSH can dispatch allowlisted Pure-Grid compute (`RS12_MOD` WASM compiles, `VM12` Stage-1 runs, `LM12` grounded recall, `BD12_PURE` verification) via `POST /api/node/exec` (lease-gated via `MC12`/`SG12`).

### 7. Clean Uninstall
```bash
systemctl --user disable --now k12-node 2>/dev/null || true
launchctl unload ~/Library/LaunchAgents/group.beto.k12-node.plist 2>/dev/null || true
rm -rf ~/.k12-node ~/.config/systemd/user/k12-node.service ~/Library/LaunchAgents/group.beto.k12-node.plist
```
