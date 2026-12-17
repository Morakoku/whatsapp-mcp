# whatsapp-mcp - Beta 0.01

**MCP assistant to control WhatsApp on Windows - no QR, no new sessions: it uses the account already linked on your PC.**

> 🧪 Beta 0.01. Early version: feedback and contributors welcome.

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
| `waweb_open` | — | Opens/reuses the tab |
| `waweb_list_chats` | — | Read only |
| `waweb_read_chat` | `to`, `last` (1-50) | Read only |
| `waweb_send_text` | `to`, `text`, `dryRun`, `confirm`, `idempotencyKey` | Destructive (sends) |

**Send safety:** a real send requires `confirm: true` (use `dryRun: true` to preview). There is also a per-contact cooldown, daily limit, minimum interval, optional allowlist and an audit log in `audit/`.

## Requirements

- Windows 10/11 with the WhatsApp desktop app linked (app mode) and/or Edge connected to WhatsApp Web (browser mode).
- Node.js 18+.
- PowerShell 5.1+ (bundled with Windows).

## Quick start

1. Clone the repo:
   ```powershell
   git clone https://github.com/Morakoku/whatsapp-mcp.git
   cd whatsapp-mcp
   ```
2. Register the MCP server in your client (OpenCode example, `opencode.json`):
   ```json
   "whatsapp-mcp": {
     "type": "local",
     "command": ["node", "C:\\path\\to\\repo\\mcp-server.js"]
   }
   ```

## Configuration

Copy `wa-config.example.json` to `wa-config.json` (git-ignored) to tune `allowlist`, `cooldownHoursPerContact`, `dailyLimitPerContact`, `quietHours`, timeouts and audit rotation.

## How it works

- `wa.ps1` - desktop app control through UI Automation.
- `mcp-server.js` - the MCP stdio server (schemas, annotations, validation, rate limiting, audit log).
- `lib.js` - pure helpers, unit tested.
- `wa-toolkit.js` - WhatsApp Web browser helpers.
- Docs: [RESEARCH-WHATSAPP-WEB.md](RESEARCH-WHATSAPP-WEB.md), [AUDIT-MCP-BEST-PRACTICES.md](AUDIT-MCP-BEST-PRACTICES.md), [docs/WHATSAPP-BUSINESS-PAGO-VS-GRATIS.md](docs/WHATSAPP-BUSINESS-PAGO-VS-GRATIS.md).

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
