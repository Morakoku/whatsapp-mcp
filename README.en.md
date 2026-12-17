# whatsapp-mcp - Beta 0.01

**MCP assistant to control WhatsApp on Windows - no QR, no new sessions: it uses the account already linked on your PC.**

> 🧪 Beta 0.01 (`0.1.0-beta`). Early version: feedback and contributors welcome.

## Engines

The active engine is **Rust** (`rust/`); the JavaScript implementation at the root is kept as reference/legacy.

```
Channels
  Desktop app (UI Automation, takes focus)  ── wa_*     ── wa.ps1
  WhatsApp Web in Edge (CDP, background)    ── waweb_*  ── browse CLI

Engines
  Rust  rust/  = active engine  (main.rs → mcp.rs → dispatch.rs → runners.rs)
  JS    root   = reference      (mcp-server.js → wa-toolkit.js)
```

Port details: [rust/README.md](rust/README.md).

## What it does

Exposes WhatsApp as MCP tools so any agent (OpenCode, Claude Code, ...) can read chats and send messages through two channels:

- **Desktop app** (`wa_*`): drives the real WhatsApp app with Windows UI Automation (it takes focus for a few seconds).
- **Background browser** (`waweb_*`): drives a WhatsApp Web tab in Edge via CDP (does not steal focus).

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

## Requirements

- Windows 10/11 with the WhatsApp desktop app linked (app mode) and/or Edge connected to WhatsApp Web (browser mode).
- **Rust engine (active):** the prebuilt `rust\target\release\whatsapp-mcp.exe` or Rust 1.89+ to build it.
- **JS engine (reference):** Node.js 18+.
- PowerShell 5.1+ (bundled with Windows).
- `browse` CLI for the browser channel (`waweb_*`).

## Quick start

**Rust engine (recommended):**

1. Build it (or use the prebuilt binary):
   ```powershell
   cargo build --release --manifest-path rust/Cargo.toml
   ```
2. Register it in your client (OpenCode example). **The `cwd` must be the repo root** (`wa.ps1`, `wa-config.json` and `audit/` live there):
   ```json
   "whatsapp-mcp": {
     "type": "local",
     "command": ["C:\\path\\to\\repo\\rust\\target\\release\\whatsapp-mcp.exe"],
     "cwd": "C:\\path\\to\\repo"
   }
   ```

**JS engine (reference/legacy):** register `node mcp-server.js` exactly as before.

## Configuration

Copy `wa-config.example.json` to `wa-config.json` (git-ignored) to tune `allowlist`, `cooldownHoursPerContact`, `dailyLimitPerContact`, `quietHours`, timeouts and audit rotation.

## Good uses

- "Read this contact's messages and summarize what they asked for."
- "Send this customer the PDF invoice with a short note." (use `dryRun` first)
- "Tell me which unread messages I have."

**Tips:** pass the contact as it appears in WhatsApp ("@contact" or "+57 300 000 0000"); use `dryRun: true` to check the text before sending; every real send is logged in `audit/`; there is a 2 s minimum between sends.

## How it works

- `wa.ps1` - desktop app control via UI Automation.
- `mcp-server.js` - the MCP stdio server (strict schemas, annotations, validation, rate limits, audit log).
- `wa-toolkit.js` - WhatsApp Web browser helpers.
- `lib.js` - pure helpers with unit tests.
- `campaign.js` - re-engagement campaign planner (only customers who wrote before) - see [docs/CAMPANAS.md](docs/CAMPANAS.md).
- `i18n.js` - ES/EN WhatsApp UI labels and language detection.
- `mcpb/`, `smithery.yaml`, `server.json` - MCP packaging - see [docs/PUBLICACION.md](docs/PUBLICACION.md).
- `tests/` - `node --test tests/`.
- Technical docs: [RESEARCH-WHATSAPP-WEB.md](RESEARCH-WHATSAPP-WEB.md), [AUDIT-MCP-BEST-PRACTICES.md](AUDIT-MCP-BEST-PRACTICES.md), [docs/WHATSAPP-BUSINESS-PAGO-VS-GRATIS.md](docs/WHATSAPP-BUSINESS-PAGO-VS-GRATIS.md).

## Known limitations

- File sending through the CLI depends on the native file dialog being reachable; on some machines it is not.
- Browser text reading uses the rendered DOM (WhatsApp encrypts message bodies in IndexedDB).
- Windows-first.

## Contributing

Ideas, comments and help are welcome - see [CONTRIBUTING.md](CONTRIBUTING.md). Good areas: browser file sending, in-chat search, i18n, packaging, testing on more WhatsApp/Windows versions.

## License

[MIT](LICENSE) © Veyra Soluciones

---

*Made with care for small, useful automation. Beta 0.01 - feedback welcome.*
