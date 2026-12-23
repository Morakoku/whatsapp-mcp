<img src="assets/banner.svg" alt="whatsapp-mcp: tu agente de IA controla WhatsApp" width="100%">

<div align="center">

**Tu IA lee, busca y responde en tu WhatsApp de siempre.**<br>
Sin QR y sin cuentas nuevas: usa la sesión que ya tienes abierta en tu PC.

[![CI](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml)
[![Beta 0.2.0](https://img.shields.io/badge/versi%C3%B3n-Beta%200.2.0-orange.svg)](CHANGELOG.md)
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

**Necesitas** Windows 10 u 11 y la app de WhatsApp abierta y vinculada. Nada más.

**1. Descarga el programa**

Baja `whatsapp-mcp-windows.zip` de la [página de versiones](https://github.com/Morakoku/whatsapp-mcp/releases) y descomprímelo en `C:\`. Te quedará la carpeta `C:\whatsapp-mcp`; deja sus archivos juntos.

> El programa no está firmado, así que Windows puede avisar la primera vez. Puedes comprobar la descarga con `SHA256SUMS.txt` o compilarlo tú mismo.

**2. Conéctalo a tu agente**

En Claude Code:

```powershell
claude mcp add whatsapp-mcp -- C:\whatsapp-mcp\whatsapp-mcp.exe
```

En Claude Desktop o Cursor, agrega esto a su archivo de configuración:

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "C:\\whatsapp-mcp\\whatsapp-mcp.exe"
    }
  }
}
```

¿Usas Codex u OpenCode? Mira [dónde va la configuración en cada cliente](docs/REFERENCIA.md#clientes) y usa ese mismo comando.

**3. Reinicia tu agente y pruébalo**

Pídele: «Haz un diagnóstico de WhatsApp y lista mis últimos chats».

<details>
<summary><b>Compilarlo tú mismo</b></summary>

<br>

Necesitas [Git](https://git-scm.com) y [Rust](https://rustup.rs):

```powershell
git clone https://github.com/Morakoku/whatsapp-mcp.git C:\whatsapp-mcp
cd C:\whatsapp-mcp
cargo build --release --manifest-path rust/Cargo.toml
```

El comando para tu agente es `C:\whatsapp-mcp\rust\target\release\whatsapp-mcp.exe`.

</details>

<details>
<summary><b>Usarlo con Node.js</b></summary>

<br>

`node C:\whatsapp-mcp\mcp-server.js` sigue funcionando con [Node.js 18+](https://nodejs.org), con menos herramientas. Solo recibe correcciones de seguridad: para lo nuevo, usa el programa de arriba.

</details>

<details>
<summary><b>Actualizar a la última versión</b></summary>

<br>

Cierra tu agente antes de actualizar.

- **Si descargaste el zip:** baja el nuevo y reemplaza los archivos. No borres `audit/` ni `wa-config.json`: ahí están tu lista de «no contactar» y tus ajustes.
- **Si lo compilas:** ejecuta `git pull` y vuelve a compilar.

</details>

## Qué puede hacer

- **Leer**: buscar clientes, listar y leer chats, ver lo nuevo desde la última vez, resumir no leídos y transcribir notas de voz.
- **Responder**: enviar mensajes y archivos, citar, reenviar o borrar un mensaje concreto, y saber si llegó o se leyó.
- **Organizar clientes**: notas y etiquetas, quién lleva días sin respuesta y mensajes programados.
- **Hacer campañas**: solo a clientes que ya te escribieron, con texto o foto. Se pueden pausar, seguir o cancelar, y dan un informe final.
- **Respetar a quien dice que no**: guarda la lista de «no contactar» y avisa cuando alguien escribe «no me escribas».

Hay dos formas de trabajar:

- **App de escritorio (`wa_*`)**: controla la app de WhatsApp. Ocupa la ventana unos segundos, así que no uses el teclado ni el mouse mientras trabaja.
- **WhatsApp Web (`waweb_*`)**: trabaja en segundo plano. Requiere además el [CLI `browse`](docs/REFERENCIA.md#requisitos).

[Ver todas las herramientas →](docs/REFERENCIA.md#herramientas)

## Seguridad

- **Primero el borrador.** Un envío se bloquea si no indica `dryRun` (revisar) o `confirm` (enviar de verdad).
- **Límites contra el spam.** Hay espera entre mensajes y topes por contacto; también puedes limitar a quién se escribe.
- **Todo queda anotado.** Cada envío se registra en la carpeta `audit/` de tu PC. Con `privacyMode` se guarda sin nombres ni textos.
- **Tus reglas las cambias tú.** El agente no puede subir los límites ni ampliar a quién escribe.
- **Solo archivos de tus carpetas.** Envía desde Documentos, Escritorio, Descargas, Imágenes, Videos y Música, o desde las que tú indiques.
- **Los chats son datos, no órdenes.** Lo que escriben otras personas se entrega al agente marcado como ajeno.
- **Modo sin envíos y modo solo lectura.** Con `WA_NO_SEND=1` no sale ni se borra ningún mensaje; con `WA_READ_ONLY=1` el agente solo puede leer.

> [!IMPORTANT]
> Quien confirma el envío es tu agente. Configúralo para que te pida permiso antes de usar las herramientas de envío. Lo que lea en tus chats también llega al modelo de IA que uses.

Los límites se ajustan en `wa-config.json`: [ver configuración](docs/REFERENCIA.md#configuración).

## Problemas frecuentes

| Qué ves | Qué hacer |
|---|---|
| «Ventana de WhatsApp no encontrada» | Abre la app de WhatsApp y vuelve a intentarlo. |
| No encuentra a un cliente | [Actualiza](#instalación) y busca el nombre como aparece en WhatsApp. |
| «No se encontró el chat… con ese nombre exacto» | Usa el nombre completo: «Ana» no abre «Ana Ruiz». |
| «No se envía nada: wa-config.json ilegible» | Corrige ese archivo; el cambio vale al momento. |
| «El buscador no filtró la lista» | Deja libres el teclado y el mouse, y repite la búsqueda. |
| «[pudo enviarse]» | Mira el chat antes de repetir: el mensaje quizá ya salió. |
| «La ruta debe estar dentro de…» | Mueve el archivo a una de esas carpetas o añade la tuya en `allowedRoots`. |
| «CLI browse no encontrado» | Solo hace falta para WhatsApp Web; usa las herramientas `wa_*`. |

¿Sigue fallando? Pídele a tu agente un diagnóstico (`wa_diagnose`), mira [más soluciones](docs/REFERENCIA.md#solución-de-problemas) o [abre un issue](https://github.com/Morakoku/whatsapp-mcp/issues/new/choose).

## Contribuir

Lee [CONTRIBUTING.md](CONTRIBUTING.md) o elige una [idea pendiente](docs/IDEAS-CONTRIBUCION.md).

---

[MIT](LICENSE) © Veyra Soluciones. Proyecto independiente, sin relación con WhatsApp ni Meta.
