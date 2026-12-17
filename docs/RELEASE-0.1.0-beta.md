# Release 0.1.0-beta - «Beta 0.01» (npm)

Guía para publicar la primera versión pública de whatsapp-mcp. La release es del **paquete npm** `@morakoku/whatsapp-mcp`: se instala con `npx` en cualquier cliente MCP. **No hay asset `.exe`**: el binario Rust es un motor opcional de desarrollo local y no forma parte de la distribución.

- Repo: https://github.com/Morakoku/whatsapp-mcp
- Paquete: `@morakoku/whatsapp-mcp`
- Tag de git previsto: `v0.1.0-beta`
- Tag de npm: `beta` (prerelease; no mueve `latest`)

---

## 1. Notas de la versión (texto para pegar)

<!-- RELEASE-NOTES:START -->

## Beta 0.01 (`0.1.0-beta`)

Primera versión pública de **whatsapp-mcp**, un servidor MCP estándar (stdio) para controlar WhatsApp desde cualquier agente (OpenCode, Claude Code/Desktop, Codex, Cursor…) usando la cuenta ya vinculada en tu PC: sin QR y sin sesiones nuevas.

### Instalación

```powershell
npx -y @morakoku/whatsapp-mcp
```

O desde el repo: `node mcp-server.js`.

Regístralo en tu cliente MCP (mismo comando en todos, solo cambia el archivo):

- **OpenCode:** `opencode.json`
- **Claude Code:** `claude mcp add whatsapp-mcp -- npx -y @morakoku/whatsapp-mcp` o `.mcp.json`
- **Claude Desktop:** `claude_desktop_config.json`
- **Codex:** `~/.codex/config.toml`
- **Cursor:** `.cursor/mcp.json`

Ejemplo:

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

### Qué incluye

- **14 herramientas MCP:** modo app de escritorio (`wa_open_app`, `wa_list_chats`, `wa_search_chats`, `wa_open_chat`, `wa_read_chat`, `wa_send_text`, `wa_send_file`), modo navegador en segundo plano (`waweb_open`, `waweb_list_chats`, `waweb_read_chat`, `waweb_send_text`), `wa_help`, `wa_status` y `wa_campaign_plan`.
- **Seguridad de envío:** `dryRun` para ensayar, `confirm: true` obligatorio para enviar, cooldown por contacto, límite diario, espera mínima, lista blanca opcional y bitácora en `audit/`.
- **Campañas de reactivación** solo para clientes que ya escribieron (cooldown, opt-out, límite diario, horario, copy personalizado).
- **Recursos y prompts MCP** (`resumir_chat`, `borrador_respuesta`, `reactivar_clientes`).
- **Motor Rust opcional** en `rust/` para desarrollo local en Windows (no se incluye en el paquete npm).

### Requisitos

- Node.js 18+.
- Windows 10/11 para el modo app (UI Automation + PowerShell) con la app de WhatsApp vinculada.
- Navegador soportado + CLI `browse` para el modo navegador (`waweb_*`).
- PowerShell 5.1+ (modo app).

### Límites conocidos

- La automatización de la app de escritorio requiere Windows; el servidor MCP es agnóstico del agente y el modo navegador funciona donde haya navegador soportado.
- Beta: la superficie de herramientas puede cambiar con el feedback.
- El envío de archivos por el CLI depende del diálogo nativo.

### Feedback

Issues: https://github.com/Morakoku/whatsapp-mcp/issues · Contribuir: [CONTRIBUTING.md](https://github.com/Morakoku/whatsapp-mcp/blob/master/CONTRIBUTING.md)

<!-- RELEASE-NOTES:END -->

---

## 2. Checklist previo

- [ ] Versión idéntica en `package.json`, `mcpb/manifest.json`, `server.json` y `rust/Cargo.toml` (`0.1.0-beta`).
- [ ] `CHANGELOG.md` actualizado con la fecha.
- [ ] CI en verde (workflow `ci.yml`: tests JS, parseo de PowerShell, `cargo fmt`/`clippy`/`test` de Rust).
- [ ] `npm test` y `npm run check` en local, sin errores.
- [ ] `cargo test --locked --manifest-path rust/Cargo.toml` en verde (motor opcional).
- [ ] `npm pack --dry-run` revisado: entran los archivos de `files` y **no** entran `wa-config.json`, `audit/`, `.git` ni el `rust/target`.
- [ ] Tarball probado en un directorio temporal (initialize responde).
- [ ] `npm whoami` con la cuenta correcta y 2FA a mano.
- [ ] El tag `v0.1.0-beta` no existe: `git tag --list v0.1.0-beta`.
- [ ] Las notas de la versión están revisadas (y guardadas aparte si se van a usar en npm/GitHub).
- [ ] README y docs actualizados (instalación npx, clientes, sin binarios como canal de distribución).

---

## 3. Comandos

```powershell
# 0) Variables
$version = '0.1.0-beta'
$tag     = "v$version"

# 1) Verificaciones
npm test
npm run check
cargo test --locked --manifest-path rust/Cargo.toml   # motor Rust opcional

# 2) Empaquetar y revisar
npm pack --dry-run
npm pack                                              # morakoku-whatsapp-mcp-0.1.0-beta.tgz

# 3) Smoke test del tarball
$tmp = Join-Path $env:TEMP 'wa-mcp-test'
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp | Out-Null
npm install --prefix $tmp .\morakoku-whatsapp-mcp-0.1.0-beta.tgz
'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}' |
  node "$tmp\node_modules\@morakoku\whatsapp-mcp\mcp-server.js"

# 4) Publicar como prerelease (tag beta)
npm login
npm publish --tag beta

# 5) Verificar
npm dist-tag ls @morakoku/whatsapp-mcp
npm view @morakoku/whatsapp-mcp@$version

# 6) Tag de git (sin assets: no hay .exe en la release)
git tag -a $tag -m "Beta 0.01 ($version)"
git push origin $tag

# 7) Probar la instalación real
'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}' |
  npx -y "@morakoku/whatsapp-mcp@beta"
```

Si algo falla después de publicar: **no reutilices la versión** (npm no permite sobrescribirla). Publica `0.1.0-beta.1` (o `0.1.1-beta`) con el arreglo y actualiza los empaquetados.

---

## 4. Después de la release

- [ ] Paquete visible en https://www.npmjs.com/package/@morakoku/whatsapp-mcp con el tag `beta`.
- [ ] `server.json` apunta a la versión publicada y se publica en el registro oficial (`mcp-publisher publish`).
- [ ] `smithery.yaml` desplegado / probado en Smithery.
- [ ] Envío a mcp.so y glama.ai.
- [ ] GitHub Pages (opcional, ver [PAGES.md](PAGES.md)) y GIF demo (ver [DEMO.md](DEMO.md)).
- [ ] Anuncio en el issue correspondiente y feedback de la beta.
