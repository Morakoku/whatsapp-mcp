# Publicación de whatsapp-mcp

Guía para empaquetar y publicar el servidor MCP. Los empaquetados viven en el repo:

| Archivo | Para qué sirve |
|---|---|
| `mcpb/manifest.json` | Extensión MCPB (`.mcpb`, instalable en Claude Desktop y clientes compatibles) |
| `smithery.yaml` | Despliegue en Smithery |
| `server.json` | Registro oficial de MCP (registry.modelcontextprotocol.io) |
| `package.json` (existente) | Publicación en npm |

> Los nombres exactos de algunos comandos de CLI (MCPB, Smithery, mcp-publisher) cambian con las versiones. Antes de un release, comprueba `--help` o la documentación del proyecto, y ajusta la versión del esquema en `server.json` si el publicador pide otra.

---

## 0. Orden recomendado

1. Publicar en **npm** (el registro oficial y Smithery apuntan al paquete npm).
2. Publicar en el **registro oficial** con `server.json`.
3. Publicar en **Smithery** con `smithery.yaml`.
4. Enviar a **mcp.so** y **glama.ai** (índices).
5. Añadir el GIF demostrativo al README.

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
| GitHub | Push al repo `Morakoku/whatsapp-mcp` y creación de release/tag. |

Guarda el token npm como variable de entorno (`NPM_TOKEN`) o en `~/.npmrc`; nunca en el repo.

---

## 2. npm

### Comprobar el nombre

```powershell
npm view whatsapp-mcp version
```

El paquete se publica como `@morakoku/whatsapp-mcp` (el nombre simple `whatsapp-mcp` ya está ocupado en npm por otro proyecto). Si cambia el scope, actualiza `identifier` en `server.json`, el nombre en `mcpb/manifest.json` y este documento.

### Empaquetar y probar

```powershell
npm pack --dry-run          # revisa qué entra (files de package.json)
npm pack                    # genera whatsapp-mcp-0.1.0-beta.tgz
```

Probar el tarball sin publicar:

```powershell
$tmp = Join-Path $env:TEMP 'wa-mcp-test'
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp | Out-Null
npm install --prefix $tmp .\whatsapp-mcp-0.1.0-beta.tgz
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
npm dist-tag ls whatsapp-mcp
npm view whatsapp-mcp@0.1.0-beta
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

También puedes desplegar desde el panel de https://smithery.ai conectando el repo de GitHub. Ten en cuenta que el servidor es Windows-first (PowerShell + UI Automation): el modo app solo funciona en una máquina Windows, así que confirma en el playground que Smithery lo admite como servidor local.

---

## 5. Índices: mcp.so y glama.ai

- **mcp.so**: envía el servidor desde su formulario de envío (https://mcp.so) indicando nombre, repo de GitHub, descripción corta, categoría y transporte (`stdio`). No requiere credenciales de npm.
- **glama.ai**: reclama/registra el servidor en https://glama.ai/mcp/servers con tu cuenta de GitHub. Glama también indexa repos públicos automáticamente; reclamar el listado permite editarlo.

En ambos casos, lo importante es un README claro: qué hace, requisitos (Windows + Node 18+), herramientas `wa_*`/`waweb_*`, configuración y ejemplo de instalación.

---

## 6. MCPB (`.mcpb`)

`mcpb/manifest.json` declara `server.type: node`, `entry_point: mcp-server.js` y `mcp_config` con `node ${__dirname}/mcp-server.js`.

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

### Qué grabar (20–30 s, 3 escenas)

1. **Leer**: prompt al agente tipo «léeme los últimos mensajes de este contacto y resúmeme qué me pidieron» → se ve la respuesta.
2. **Dry run**: envío con `dryRun: true` mostrando el texto exacto antes de mandar.
3. **Envío real**: `confirm: true` y el mensaje apareciendo en WhatsApp.
   *(Opcional: `waweb_*` en segundo plano para mostrar que no roba foco.)*

### Cómo

- Usa un contacto de prueba y **difumina números, nombres y mensajes reales**.
- Herramientas: **ScreenToGif** (Windows, editor de frames incluido), **LICEcap** (simple) u **OBS Studio** (1080p + edición).
- Exporta 15–30 fps, ancho 900–1200 px, y optimiza con **gifski** o ezgif hasta dejarlo por debajo de ~5 MB.
- Colócalo en `README.md` justo debajo del banner (`assets/demo.gif`) con una línea de caption.

---

## 8. Checklist de release

- [ ] Versión idéntica en `package.json`, `server.json`, `mcpb/manifest.json`, `rust/Cargo.toml` y tag de git.
- [ ] `npm test` y `npm run check` en verde.
- [ ] `npm publish --tag beta` y paquete visible en npm.
- [ ] `mcp-publisher publish` y servidor visible en el registro oficial.
- [ ] `smithery deploy` y prueba en el playground.
- [ ] Envío a mcp.so y glama.ai.
- [ ] GIF actualizado en el README.
