<img src="assets/banner.svg" alt="whatsapp-mcp: tu agente de IA controla WhatsApp" width="100%">

<div align="center">

**Tu IA lee, busca y responde en tu WhatsApp de siempre.**<br>
Sin QR y sin cuentas nuevas: usa la sesión que ya tienes abierta en tu PC.

[![CI](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml)
[![Beta 0.1.1](https://img.shields.io/badge/versi%C3%B3n-Beta%200.1.1-orange.svg)](CHANGELOG.md)
[![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4.svg)](#instalación)
[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-green.svg)](LICENSE)

[Instalación](#instalación) · [Qué puede hacer](#qué-puede-hacer) · [Seguridad](#seguridad) · [Problemas frecuentes](#problemas-frecuentes) · [Referencia](docs/REFERENCIA.md)

</div>

![Demo: el agente lee un chat, prepara un borrador y planifica una campaña](assets/demo.gif)

Funciona con cualquier agente compatible con [MCP](https://modelcontextprotocol.io): Claude, Codex, Cursor, OpenCode…

## Pídeselo con tus palabras

> «Busca a Ana y resúmeme qué me pidió.»
>
> «Contéstale que sí, pero muéstrame el borrador antes.»
>
> «¿Qué chats tengo sin leer?»
>
> «Planifica un mensaje para estos clientes que ya me escribieron.»

## Instalación

**Necesitas** Windows 10 u 11, [Node.js 18+](https://nodejs.org), [Git](https://git-scm.com) y la app de WhatsApp abierta y vinculada.

**1. Descarga el proyecto**

```powershell
git clone https://github.com/Morakoku/whatsapp-mcp.git C:\whatsapp-mcp
```

**2. Conéctalo a tu agente**

En Claude Code:

```powershell
claude mcp add whatsapp-mcp -- node C:\whatsapp-mcp\mcp-server.js
```

En Claude Desktop o Cursor, agrega esto a su archivo de configuración:

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "node",
      "args": ["C:\\whatsapp-mcp\\mcp-server.js"]
    }
  }
}
```

¿Usas Codex u OpenCode? Mira [dónde va la configuración en cada cliente](docs/REFERENCIA.md#clientes) y usa ese mismo comando.

**3. Reinicia tu agente y pruébalo**

Pídele: «Comprueba el estado de WhatsApp y lista mis últimos chats».

<details>
<summary><b>Motor Rust: más rápido y con más herramientas (opcional)</b></summary>

<br>

Necesitas [Rust](https://rustup.rs). Compílalo:

```powershell
cd C:\whatsapp-mcp
cargo build --release --manifest-path rust/Cargo.toml
```

En la configuración de tu agente, cambia el comando por `C:\whatsapp-mcp\rust\target\release\whatsapp-mcp.exe`, sin argumentos. Más detalles en [rust/README.md](rust/README.md).

</details>

<details>
<summary><b>Actualizar a la última versión</b></summary>

<br>

```powershell
cd C:\whatsapp-mcp
git pull
```

Si usas el motor Rust, cierra tu agente y vuelve a compilarlo. Después, reinicia el agente.

</details>

## Qué puede hacer

| | Node.js | Motor Rust |
|---|:---:|:---:|
| Buscar clientes, listar y leer chats | ✅ | ✅ |
| Enviar mensajes y archivos | ✅ | ✅ |
| Planificar campañas de reactivación | ✅ | ✅ |
| Usar WhatsApp Web en segundo plano | ✅ | ✅ |
| Responder citando, reenviar y borrar desde la app | — | ✅ |
| Resumir no leídos y exportar chats | — | ✅ |
| Respetar la lista de «no contactar» | ✅ | ✅ |
| Plantillas y envío de campañas | — | ✅ |

Hay dos formas de trabajar:

- **App de escritorio (`wa_*`)**: controla la app de WhatsApp. Ocupa la ventana unos segundos, así que no uses el teclado ni el mouse mientras trabaja.
- **WhatsApp Web (`waweb_*`)**: trabaja en segundo plano. Requiere además el [CLI `browse`](docs/REFERENCIA.md#requisitos).

[Ver todas las herramientas →](docs/REFERENCIA.md#herramientas)

## Seguridad

- **Primero el borrador.** Un envío se bloquea si no indica `dryRun` (revisar) o `confirm` (enviar de verdad).
- **Límites contra el spam.** Hay espera entre mensajes y topes por contacto; también puedes limitar a quién se escribe.
- **Todo queda anotado.** Cada envío se registra en la carpeta `audit/` de tu PC.
- **Modo sin envíos.** Con `WA_NO_SEND=1` no sale ningún mensaje real.

> [!IMPORTANT]
> Quien confirma el envío es tu agente. Configúralo para que te pida permiso antes de usar las herramientas de envío. Lo que lea en tus chats también llega al modelo de IA que uses.

Los límites se ajustan en `wa-config.json`: [ver configuración](docs/REFERENCIA.md#configuración).

## Problemas frecuentes

| Qué ves | Qué hacer |
|---|---|
| «Ventana de WhatsApp no encontrada» | Abre la app de WhatsApp y vuelve a intentarlo. |
| No encuentra a un cliente | [Actualiza](#instalación) y busca el nombre como aparece en WhatsApp. |
| «No se encontró el chat… con ese nombre exacto» | Usa el nombre completo: «Ana» no abre «Ana Ruiz». |
| «No se envía nada: wa-config.json ilegible» | Corrige ese archivo y reinicia tu agente. |
| «El buscador no filtró la lista» | Deja libres el teclado y el mouse, y repite la búsqueda. |
| «CLI browse no encontrado» | Solo hace falta para WhatsApp Web; usa las herramientas `wa_*`. |

¿Sigue fallando? Mira [más soluciones](docs/REFERENCIA.md#solución-de-problemas) o [abre un issue](https://github.com/Morakoku/whatsapp-mcp/issues/new/choose).

## Contribuir

Lee [CONTRIBUTING.md](CONTRIBUTING.md) o elige una [idea pendiente](docs/IDEAS-CONTRIBUCION.md).

---

[MIT](LICENSE) © Veyra Soluciones. Proyecto independiente, sin relación con WhatsApp ni Meta.
