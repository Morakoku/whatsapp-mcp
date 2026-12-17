# whatsapp-mcp - Beta 0.1.1

[![CI](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
[![Beta 0.1.1](https://img.shields.io/badge/version-0.1.0--beta-orange.svg)](CHANGELOG.md)
[![Transport: stdio](https://img.shields.io/badge/transport-stdio-blue.svg)](#clients)
[![Windows: app mode](https://img.shields.io/badge/Windows-app%20mode-0078D6.svg)](#requirements)
[![Rust: optional engine](https://img.shields.io/badge/Rust-optional%20engine-CE422B.svg)](rust/README.md)

**Standard MCP server (stdio) for WhatsApp: read chats and send messages from any agent (OpenCode, Claude Code/Desktop, Codex, Cursor...) using the account already linked on your PC - no QR, no new sessions.**

> 🧪 Beta 0.1.1 (`0.1.1`). Early version: feedback and contributors welcome.

![whatsapp-mcp demo](assets/demo.gif)

> 🎬 22 s demo (GIF; [▶ full MP4](assets/demo.mp4)) - made with [HyperFrames](https://hyperframes.heygen.com) from `demo/index.html`. Script in [docs/DEMO.md](docs/DEMO.md).

## Engines and channels

The **distribution channel** is the standard MCP server (stdio) from the npm package: `mcp-server.js` + `lib.js` (Node.js 18+). It speaks plain MCP, so it works the same in any client (OpenCode, Claude Code/Desktop, Codex, Cursor...).

The **Rust engine** (`rust/`) is a complete, **optional** port meant for local Windows development (single binary, faster). **It is not the distribution channel**: it is not published to npm.

```
Channels
  Desktop app (UI Automation, takes focus)  ── wa_*     ── wa.ps1   (Windows only)
  WhatsApp Web in the background (CDP)      ── waweb_*  ── browse CLI

Engines
  JS    root   = the server we ship  (mcp-server.js → wa-toolkit.js)
  Rust  rust/  = optional dev engine (main.rs → mcp.rs → dispatch.rs → runners.rs)
```

Port details: [rust/README.md](rust/README.md).

## What it does

Exposes WhatsApp as MCP tools so any agent (OpenCode, Claude Code/Desktop, Codex, Cursor...) can read chats and send messages through two channels:

| Channel | How | Steals focus? |
|---|---|---|
| **Desktop app** (UI Automation, Windows only) | Drives the real WhatsApp app installed on Windows | Yes, for a few seconds |
| **Background browser** (CDP) | Drives its own WhatsApp Web tab in a supported browser | No |

## Tools

| Tool | Params | Kind |
|---|---|---|
| `wa_help` | — | Tutorial |
| `wa_status` | — | Diagnostics (app + browser) |
| `wa_open_app` | — | Opens the app |
| `wa_list_chats` | `limit`, `offset` | Read only |
| `wa_search_chats` | `to` | Read only |
| `wa_open_chat` | `to` | Opens and verifies recipient |
| `wa_read_chat` | `to`, `last` (1-50) | Read only |
| `wa_send_text` | `to`, `text`, `dryRun`, `confirm`, `idempotencyKey` | Destructive (sends) |
| `wa_send_file` | `to`, `path`, `caption`, `dryRun`, `confirm`, `idempotencyKey` | Destructive (sends) |
| `wa_campaign_plan` | `clients[]`, `template`, `variants`, `cooldownDays`, `maxPerDay`, `minGapSeconds`, `maxGapSeconds`, `quietHours` | Plans campaigns (never sends) |
| `waweb_open` | — | Opens/reuses the tab |
| `waweb_list_chats` | — | Read only |
| `waweb_read_chat` | `to`, `last` (1-50) | Read only |
| `waweb_send_text` | `to`, `text`, `dryRun`, `confirm`, `idempotencyKey` | Destructive (sends) |

**Send safety:** a real send requires `confirm: true` (use `dryRun: true` to preview). There is also a per-contact cooldown, daily limit, minimum interval, optional allowlist and an audit log in `audit/`.

**`idempotencyKey` caveat:** results are kept 24 h only for real sends, but a used key stays reserved for 5 minutes - do not reuse the same key between a dry run and the real send.

**Browser mode:** `waweb_*` needs the `browse` CLI installed and a supported browser connected (Edge/Chrome); if missing, those tools return an explanatory error and the rest keeps working.

## Clients

The server speaks standard MCP over **stdio**, so the same command works in every client:

```powershell
npx -y @morakoku/whatsapp-mcp
```

If the package is not on npm yet, clone the repo and use `node mcp-server.js` (same config, different `command`/`args`). Only **where** you declare the server changes:

| Client | File / command |
|---|---|
| OpenCode | `opencode.json` |
| Claude Code | `claude mcp add` or `.mcp.json` |
| Claude Desktop | `claude_desktop_config.json` |
| Codex | `~/.codex/config.toml` (TOML) |
| Cursor | `~/.cursor/mcp.json` or `.cursor/mcp.json` |

**OpenCode** (`opencode.json`):

```json
{
  "mcp": {
    "whatsapp-mcp": {
      "type": "local",
      "command": ["npx", "-y", "@morakoku/whatsapp-mcp"],
      "enabled": true
    }
  }
}
```

**Claude Code** (terminal):

```powershell
claude mcp add whatsapp-mcp -- npx -y @morakoku/whatsapp-mcp
```

or `.mcp.json`:

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "npx",
      "args": ["-y", "@morakoku/whatsapp-mcp"]
    }
  }
}
```

**Claude Desktop** (`claude_desktop_config.json`):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "npx",
      "args": ["-y", "@morakoku/whatsapp-mcp"]
    }
  }
}
```

**Codex** (`~/.codex/config.toml`, TOML):

```toml
[mcp_servers.whatsapp-mcp]
command = "npx"
args = ["-y", "@morakoku/whatsapp-mcp"]
```

**Cursor** (`.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "npx",
      "args": ["-y", "@morakoku/whatsapp-mcp"]
    }
  }
}
```

Notes:
- During the beta the package is published under the `beta` tag: if `latest` does not exist yet, use `@morakoku/whatsapp-mcp@beta` (`npx -y @morakoku/whatsapp-mcp@beta`).
- On Windows, if `npx` does not start from the client, use `cmd /c npx -y @morakoku/whatsapp-mcp` or the full path to `npx.cmd`.
- `wa-config.json` is read from the server's working directory; if your client supports `cwd`, point it to the folder with your config (and `audit/`).
- To use the optional Rust engine in development, register the `.exe` with `cwd` = repo root (see [Quick start](#quick-start)).

**Full catalog (Rust engine, 43 tools):** beyond the ones above it includes `wa_metrics`, `wa_reply`, `wa_forward`, `wa_delete_message`, `wa_search_in_chat`, `wa_download_media`, `wa_mark_read`, `wa_group_info`, `wa_copy_generate`, `wa_export_chat`, `wa_contact_lookup`, `wa_optout_add/list`, `wa_templates_save/list`, `wa_config_get/set`, `wa_audit_tail`, `wa_idem_clear`, `wa_health`, `wa_unread_summary`, `wa_campaign_apply` and the `waweb_*` ones (`status`, `search_messages`, `send_file`, `reply`, `mark_read`, `download_media`, `export_contacts`). Live list via `wa_help`.

## Configuration

Copy `wa-config.example.json` to `wa-config.json` (git-ignored) to tune `allowlist`, `cooldownHoursPerContact`, `dailyLimitPerContact`, `quietHours`, timeouts and audit rotation.

## Requirements

- **Node.js 18+** for the npm/npx server (the distribution channel). Alternative: the optional Rust `.exe`.
- **Windows 10/11** for app mode (UI Automation + PowerShell), with the WhatsApp desktop app linked.
- **A supported browser + the `browse` CLI** for browser mode (`waweb_*`); usable on Windows, macOS or Linux wherever `browse` works.
- PowerShell 5.1+ (bundled with Windows; app mode only).
- **Rust 1.89+ only if you want to build the optional engine** (`rust/`).

## Quick start

**Option A - npm/npx (distribution channel):**

```powershell
npx -y @morakoku/whatsapp-mcp
```

Register it in your client as shown in [Clients](#clients). If the package is not published yet, use option B.

**Option B - from the repo:**

```powershell
git clone https://github.com/Morakoku/whatsapp-mcp.git
cd whatsapp-mcp
node mcp-server.js
```

And in your client (example using the `mcpServers` format of Claude/Cursor):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "node",
      "args": ["C:\\path\\to\\repo\\mcp-server.js"]
    }
  }
}
```

**Optional Rust engine (local Windows development):**

1. Build it (or use the prebuilt binary):
   ```powershell
   cargo build --release --manifest-path rust/Cargo.toml
   ```
2. Register it in your client (OpenCode example, `opencode.json`). **The `cwd` must be the repo root** (`wa.ps1`, `wa-config.json` and `audit/` live there):
   ```json
   "whatsapp-mcp": {
     "type": "local",
     "command": ["C:\\path\\to\\repo\\rust\\target\\release\\whatsapp-mcp.exe"],
     "cwd": "C:\\path\\to\\repo"
   }
   ```

Done: your agent now has the `wa_*` / `waweb_*` tools.

## Good uses

- "Read this contact's messages and summarize what they asked for."
- "Send this customer the PDF invoice with a short note." (use `dryRun` first)
- "Tell me which unread messages I have."

**Tips:** pass the contact as it appears in WhatsApp ("@contact" or "+57 300 000 0000"); use `dryRun: true` to check the text before sending; every real send is logged in `audit/`; there is a 2 s minimum between sends.

## How it works

- `mcp-server.js` - **the MCP server we distribute via npm** (stdio), with strict schemas, annotations, validation, rate limits and audit log.
- `rust/` - **optional development engine** in Rust: a complete port of the server (stdio JSON-RPC, all 14 tools, send rules, idempotency, audit). Not published to npm. See [rust/README.md](rust/README.md).
- `wa.ps1` - desktop app control via UI Automation (PowerShell).
- `wa-toolkit.js` - WhatsApp Web browser helpers (IndexedDB/DOM).
- `lib.js` - pure helpers (normalization, limits, error codes) with unit tests.
- `campaign.js` - re-engagement campaign planner (only customers who wrote before) - see [docs/CAMPANAS.md](docs/CAMPANAS.md).
- `i18n.js` - ES/EN WhatsApp UI labels and language detection.
- `mcpb/`, `smithery.yaml`, `server.json` - MCP packaging - see [docs/PUBLICACION.md](docs/PUBLICACION.md).
- `docs/` - guides: publishing, campaigns, GIF demo, contribution ideas, GitHub Pages, release and video tutorial.
- `tests/` - `node --test tests/`.
- Technical docs: [RESEARCH-WHATSAPP-WEB.md](RESEARCH-WHATSAPP-WEB.md), [AUDIT-MCP-BEST-PRACTICES.md](AUDIT-MCP-BEST-PRACTICES.md), [docs/WHATSAPP-BUSINESS-PAGO-VS-GRATIS.md](docs/WHATSAPP-BUSINESS-PAGO-VS-GRATIS.md).

## Known limitations

- File sending through the CLI depends on the native file dialog being reachable; on some machines it is not.
- Browser text reading uses the rendered DOM (WhatsApp encrypts message bodies in IndexedDB).
- Desktop app automation (UI Automation) requires Windows. The MCP server itself is standard stdio, so the agent can run elsewhere and browser mode works wherever a supported browser and the `browse` CLI are available.

## Contributing

Ideas, comments and help are welcome - see [CONTRIBUTING.md](CONTRIBUTING.md) and [CONTRIBUTORS.md](CONTRIBUTORS.md). Good areas: browser file sending, in-chat search, i18n, packaging, testing on more WhatsApp/Windows versions.

## License

[MIT](LICENSE) © Veyra Soluciones

---

*Made with care for small, useful automation. Beta 0.1.1 - feedback welcome.*
