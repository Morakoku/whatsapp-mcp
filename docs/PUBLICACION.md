# Publicación de whatsapp-mcp

Guía para empaquetar y publicar el servidor MCP. Los empaquetados viven en el repo:

| Archivo | Para qué sirve |
|---|---|
| `mcpb/manifest.json` | Extensión MCPB (`.mcpb`, instalable en Claude Desktop y clientes compatibles) |
| `smithery.yaml` | Despliegue en Smithery |
| `server.json` | Registro oficial de MCP (registry.modelcontextprotocol.io) |
| `package.json` (existente) | Publicación en npm |

> Los nombres exactos de algunos comandos de CLI (MCPB, Smithery, mcp-publisher) cambian con las versiones. Antes de un release, comprueba `--help` o la documentación del proyecto, y ajusta la versión del esquema en `server.json` si el publicador pide otra.

> **Canal de distribución:** el servidor MCP estándar (stdio) publicado en npm como `@morakoku/whatsapp-mcp` (`mcp-server.js`). Funciona con cualquier cliente MCP (OpenCode, Claude Code/Desktop, Codex, Cursor…). El **motor Rust** (`rust/`) es un port opcional para desarrollo local en Windows: no se publica en npm ni es el canal de distribución.

---

## 0. Orden recomendado

1. Publicar en **npm** con el tag `beta` (canal de distribución; ver [RELEASE-0.1.0-beta.md](RELEASE-0.1.0-beta.md)).
2. Crear el **tag de git** `v0.1.0-beta`.
3. Publicar en el **registro oficial** con `server.json`.
4. Publicar en **Smithery** con `smithery.yaml`.
5. Enviar a **mcp.so** y **glama.ai** (índices).
6. Añadir el GIF demostrativo al README (y, si se activa, GitHub Pages).

Antes de empezar: la versión debe ser la misma en `package.json`, `mcpb/manifest.json`, `server.json`, `rust/Cargo.toml` y el tag de git (`0.1.0-beta`).

---

## 1. Credenciales necesarias

| Destino | Credencial / cuenta |
|---|---|
| npm | Cuenta npm con 2FA. Token *granular* o *automation* con permiso de publicar (o `npm login` interactivo). |
| Registro oficial MCP | Cuenta de GitHub `Morakoku` (el namespace `io.github.Morakoku/...` se verifica por OAuth de GitHub) o un token DNS del dominio si se usa namespace propio. |
| Smithery | Cuenta Smithery (login con GitHub). |
| mcp.so | Envío por formulario; normalmente solo el repo público y una descripción. |
| glama.ai | Cuenta GitHub para reclamar el listado. |
| GitHub | Push al repo `Morakoku/whatsapp-mcp` y creación del tag `v0.1.0-beta`. |

Guarda el token npm como variable de entorno (`NPM_TOKEN`) o en `~/.npmrc`; nunca en el repo.

---

## 2. npm

### Estado del nombre

El paquete se publica como **`@morakoku/whatsapp-mcp`** (scope de la cuenta). El nombre simple `whatsapp-mcp` ya está ocupado en npm por otro proyecto, así que **no existe** como paquete nuestro: hay que usar siempre el nombre scoped.

- `package.json`: `"name": "@morakoku/whatsapp-mcp"`, `"publishConfig": { "access": "public" }` y `bin` `whatsapp-mcp`.
- `server.json`: `identifier` del paquete npm = `@morakoku/whatsapp-mcp`.
- `mcpb/manifest.json`: `name` visible `whatsapp-mcp` (es el nombre de la extensión, no el del paquete npm).

Si el scope cambia, actualiza a la vez `package.json`, `server.json`, este documento y las notas de release.

### Comprobar el nombre

```powershell
npm view @morakoku/whatsapp-mcp version
npm view @morakoku/whatsapp-mcp@beta version
```

### Instalación vía npx

Una vez publicado en npm, se puede arrancar sin instalar nada:

```powershell
npx -y @morakoku/whatsapp-mcp@beta
```

Y registrar en el cliente MCP (ejemplo OpenCode), usando el tag `beta` mientras no haya versión estable:

```json
"whatsapp-mcp": {
  "type": "local",
  "command": ["npx", "-y", "@morakoku/whatsapp-mcp@beta"]
}
```

Ojo: el paquete npm incluye el servidor JS (`mcp-server.js`), no el `.exe` de Rust. El motor Rust es opcional para desarrollo local en Windows y no se instala con `npx`.

### Empaquetar y probar

```powershell
npm pack --dry-run          # revisa qué entra (files de package.json)
npm pack                    # genera morakoku-whatsapp-mcp-0.1.0-beta.tgz
```

Probar el tarball sin publicar:

```powershell
$tmp = Join-Path $env:TEMP 'wa-mcp-test'
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp | Out-Null
npm install --prefix $tmp .\morakoku-whatsapp-mcp-0.1.0-beta.tgz
```

Y hacer un smoke test del servidor stdio (responde al `initialize`):

```powershell
'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}' |
  node .\mcp-server.js
```

Debe imprimir una respuesta JSON con `serverInfo` (`whatsapp-mcp`, `0.1.0-beta`).

### Publicar

`0.1.0-beta` es una preventa (prerelease): publícala con el tag `beta` para no mover `latest`.

```powershell
npm login                   # o configura NPM_TOKEN
npm publish --tag beta
npm dist-tag ls @morakoku/whatsapp-mcp
npm view @morakoku/whatsapp-mcp@0.1.0-beta
```

Para una versión estable posterior:

```powershell
npm version patch          # o minor/major
npm publish
```

---

## 3. Registro oficial de MCP (registry.modelcontextprotocol.io)

`server.json` usa `name: io.github.Morakoku/whatsapp-mcp` (namespace de GitHub) y el paquete npm como transporte stdio.

1. Instala `mcp-publisher` (binario oficial de las releases de `modelcontextprotocol/registry`, o vía el gestor indicado en la doc del registro).
2. Valida y autentícate:

   ```powershell
   mcp-publisher validate server.json
   mcp-publisher login github     # abre OAuth de GitHub
   ```

3. Publica desde la raíz del repo (donde está `server.json`):

   ```powershell
   mcp-publisher publish
   ```

4. Verifica en https://registry.modelcontextprotocol.io o con la API del registro:

   ```powershell
   Invoke-RestMethod 'https://registry.modelcontextprotocol.io/v0/servers?search=whatsapp-mcp'
   ```

Requisitos habituales: el paquete npm de la misma versión ya debe existir y el `$schema` de `server.json` debe ser una versión aceptada por el publicador. Si `mcp-publisher` rechaza el esquema, actualiza esa URL a la versión vigente que indique el error.

---

## 4. Smithery

`smithery.yaml` define `startCommand` (stdio) con un `commandFunction` que arranca `node mcp-server.js`. La configuración real del servidor se hace por `wa-config.json` (allowlist, cooldown, límite diario, horario de silencio…).

```powershell
npm install -g @smithery/cli
smithery --help                 # confirma los subcomandos de tu versión
smithery dev                    # prueba local con el startCommand
smithery deploy                 # o conecta el repo desde smithery.ai
```

También puedes desplegar desde el panel de https://smithery.ai conectando el repo de GitHub. Ten en cuenta que la automatización de la app de escritorio es Windows-only (PowerShell + UI Automation), así que confirma en el playground que Smithery lo admite como servidor local. `smithery.yaml` arranca el servidor stdio (`node mcp-server.js`), el mismo que se distribuye por npm.

---

## 5. Índices: mcp.so y glama.ai

- **mcp.so**: envía el servidor desde su formulario de envío (https://mcp.so) indicando nombre, repo de GitHub, descripción corta, categoría y transporte (`stdio`). No requiere credenciales de npm.
- **glama.ai**: reclama/registra el servidor en https://glama.ai/mcp/servers con tu cuenta de GitHub. Glama también indexa repos públicos automáticamente; reclamar el listado permite editarlo.

En ambos casos, lo importante es un README claro: qué hace, requisitos (Node 18+; Windows 10/11 solo para el modo app de escritorio), herramientas `wa_*`/`waweb_*`, configuración y ejemplo de instalación.

---

## 6. MCPB (`.mcpb`)

`mcpb/manifest.json` declara `server.type: node`, `entry_point: mcp-server.js` y `mcp_config` con `node ${__dirname}/mcp-server.js`. Es decir, el `.mcpb` empaqueta el mismo servidor JS que se distribuye por npm; el motor Rust es opcional y no forma parte del bundle.

El bundle debe contener el runtime completo (manifest + `mcp-server.js`, `lib.js`, `campaign.js`, `humanizer.js`, `i18n.js`, `wa.ps1`, `wa-toolkit.js`) en su raíz. Prepara un directorio temporal para no ensuciar el repo:

```powershell
$stage = Join-Path $env:TEMP 'whatsapp-mcpb'
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item mcpb\manifest.json $stage
Copy-Item mcp-server.js, lib.js, campaign.js, humanizer.js, i18n.js, wa.ps1, wa-toolkit.js $stage
```

Valida y empaqueta con el CLI oficial (paquete `@anthropic-ai/mcpb`, bin `mcpb`; revisa su README por si cambia el nombre):

```powershell
npx @anthropic-ai/mcpb validate $stage
npx @anthropic-ai/mcpb pack $stage
```

Prueba final: instala el `.mcpb` generado en Claude Desktop (Ajustes → Extensiones → instalar desde archivo) o en otro cliente compatible, y pide una herramienta `wa_help`.

---

## 7. GIF demostrativo para el README

El guion completo de las 3 escenas, los prompts exactos y cómo optimizarlo están en [DEMO.md](DEMO.md). Resumen:

### Qué grabar (20–30 s, 3 escenas)

1. **Leer**: prompt al agente tipo «léeme los últimos mensajes de este contacto y resúmeme qué me pidieron» → se ve la respuesta.
2. **Dry run**: envío con `dryRun: true` mostrando el texto exacto antes de mandar.
3. **Campaña**: `wa_campaign_plan` con 3 clientes que ya escribieron → se ve la cola planificada (no envía).
   *(Opcional: `waweb_*` en segundo plano para mostrar que no roba foco.)*

### Cómo

- Usa un contacto de prueba y **difumina números, nombres y mensajes reales**.
- Herramientas: **ScreenToGif** (Windows, editor de frames incluido), **LICEcap** (simple) u **OBS Studio** (1080p + edición).
- Exporta 15 fps, ancho 900–1200 px, y optimiza con **gifski** o ezgif hasta dejarlo por debajo de ~5 MB.
- Colócalo en `README.md` justo debajo del banner (`assets/demo.gif`) con una línea de caption.

---

## 8. Checklist de release

- [ ] Versión idéntica en `package.json`, `server.json`, `mcpb/manifest.json`, `rust/Cargo.toml` y tag de git.
- [ ] `npm test` y `npm run check` en verde.
- [ ] `cargo test --locked --manifest-path rust/Cargo.toml` en verde.
- [ ] `npm publish --tag beta` completado y tag de git `v0.1.0-beta` creado (ver [RELEASE-0.1.0-beta.md](RELEASE-0.1.0-beta.md)).
- [ ] `npm publish --tag beta` y paquete visible en npm como `@morakoku/whatsapp-mcp`.
- [ ] `mcp-publisher publish` y servidor visible en el registro oficial.
- [ ] `smithery deploy` y prueba en el playground.
- [ ] Envío a mcp.so y glama.ai.
- [ ] GIF actualizado en el README (guion en [DEMO.md](DEMO.md)).
