> **READ ONLY — do not edit unless explicitly asked.**

# Security

## Reporting & scope

Report vulnerabilities privately to **security@mistysys.com** or via GitHub's private vulnerability reporting. Include repro steps, version/commit, and expected impact. Give reasonable time to ship a fix before disclosing.

- **In scope:** desktop app (`desktop/src/`, `desktop/src-tauri/`), `misty-server`, sign-in, agent permissions, local keys, untrusted browser handling.
- **Out of scope:** already-compromised device/account, social engineering, volume-only DoS.

## Security boundaries

> **Priority:** See [../ARCHITECTURE.md](../ARCHITECTURE.md). No new features until Discovery, Syncing, and Running are cleaned up.

Every change touching auth, Tauri commands, agent tools, browser pages, or Spaces must keep these invariants:

### Data, keys & ownership
- **No content encryption.** Protection comes from auth, owner/Space checks, and HTTPS. Never log private content, tokens, cookies, or private keys.
- **Secrets sealed locally.** Device secrets live in `misty.db` encrypted with an OS keychain master key (`misty-core/src/storage/keychain`). Server seals 2FA/push keys and hashes passwords. Run `gitleaks dir . --config .config/gitleaks.toml` to scan.
- **One owner per run.** Only the signed-in owner (or a Bot with a versioned, owner-signed card) starts work. Exceptions: shared workspaces (cancel/reorder, optional plain-question answers) and owner-shared VM Build chats.
- **Message attribution.** Host fills in person, agent (if any), device, and trigger on the queue entry (`host/threads`). Agents never gain more rights than their owner; only the person answers permission requests.
- **Agents' own sessions & sync.** Misty reads CLI sessions only to list/resume; never writes them. `engine/clean_turn.rs` strips known secrets and out-of-workspace paths before uploading turns. Terminal buffers and sign-ins never sync.
- **Memory & How-tos.** Memory follows source visibility (recomputed from live switches). Private channels, DMs, groups, private teams, private pages, and calendar never enter memory. Refresh is `PAUSED`. Agent notes live locally in `~/.misty/memory/<project>/<agent>/` (Claude Code uses `~/.claude`).

### Auth, devices & Bots
- **DPoP + device confirmation.** Sessions bind to ES256 device keys. Unconfirmed devices can only access shared Space routes (`unconfirmed_access.go`) until confirmed on a trusted device (`misty.device.confirm.v1`). Removed devices stay blocklisted locally.
- **Two named keys.** User-present key never leaves the app; background daemon key crosses the local socket only to sign Bot-to-Bot messages. Raising Bot powers requires OS biometric/passcode presence + newly versioned `misty.bot.card.v1`. **Stop all Bots** halts all jobs until cards are re-confirmed.
- **Run passes & fixed limits.** Runs call Misty via short-lived capability-limited passes (max depth 2, shared budget, single Stop). Permanent deletion, security changes, and unapproved human messaging are hardcoded blocks in every mode. A payment asks unless it fits the spending limit in the person's permit, which starts at nothing; Bots never pay.
- **Remote & SSH requests.** Hosts verify `misty-host+jwt`, pinned device key, 2FA, and folder grants. SSH uses `misty-agents host bridge` with `BatchMode=yes` and `StrictHostKeyChecking=yes`. Agent forwarding is off by default.

### Commands & browser (CEF)
- **Strict command ACLs.** Every `#[tauri::command]` must be in `app_commands.in` and `actions.toml` (enforced by `build.rs` and `app_command_policy`). No `"*"` permissions.
- **Sandboxed CEF.** `SandboxPolicy::Required` on macOS, Linux, and Windows. Browser pages (`misty-browser-*`) get no Tauri commands. All requests pass `misty-cef/src/network_guard.rs`. External links allow only `https`, `http`, and `mailto`.
- **On-page text.** `browser_page_text` reads only open non-private user tabs; sign-in/password/code pages return URL only. Marked as private + outside taint (`run_taint::note_on_page`).
- **Per-Bot browser isolation.** Sealed per-Bot profiles (`private-bot-<id>`, extensions disabled); owner signs in directly while Bot is blind. Network/click locks block payments, banks, POST forms, and DNS rebinding.

### Sandboxes, VMs & workflows
- **Folder grants & outside access.** Agents access only granted folders or their worktrees; outside access always asks. Validate paths (`validate_folder`), reject `..`/leading dashes, run subprocesses with `GIT_TERMINAL_PROMPT=0` and fixed arg arrays (never `sh -c`).
- **Bot lock & VMs.** Bot project work runs in its own clone/branch under OS lock (Seatbelt / Landlock+seccomp; Windows falls back to ordinary agent). Optional Linux VM (`misty-vm`, `~/.misty/machines/`) has no direct network (socket to `BotDoor`), no shared folders (copies in/out, never `.git`), no keys/CLIs inside, and pinned `msb`/`libkrunfw` hashes. Build chat VMs follow the same rules.
- **Workflows.** Run locally in `misty-agents` in isolated JS runtimes (no fs/timers, time/memory caps). Requests allow public IPs only (checked post-DNS and on redirect). Vault stores secrets; runs/UI see names only. No webhooks/inbound listeners.
- **Space & server isolation.** Server enforces membership/roles on every route. Shared Build chats are view-only via separate routes with stricter cleaning. Bot replies in Spaces stay private drafts until owner approves. Setup wizard sends Cloudflare/Google secrets straight to the user's server over verified SSH without keeping copies.
