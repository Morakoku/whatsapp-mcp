#!/usr/bin/env node
// whatsapp-mcp - servidor MCP (stdio, JSON-RPC por líneas)
// Envuelve wa.ps1 (UI Automation de la app de WhatsApp de escritorio) como herramientas MCP.
// Siguiendo las guías de modelcontextprotocol.io (Tools) y "Writing effective tools for agents" (Anthropic):
// - descripciones que dicen cuándo usar cada herramienta y qué devuelven
// - inputSchema estricto (additionalProperties:false) y outputSchema con structuredContent
// - annotations (readOnlyHint / destructiveHint / idempotentHint)
// - errores de ejecución con isError y mensajes accionables; errores de protocolo solo para peticiones inválidas
// - límite de frecuencia en envíos y bitácora de auditoría para acciones que mutan el mundo real
const { execFile } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');
const readline = require('node:readline');

const WA_PS1 = path.join(__dirname, 'wa.ps1');
const AUDIT_DIR = path.join(__dirname, 'audit');
const SERVER = { name: 'whatsapp-mcp', version: '0.1.0-beta' };
const MIN_SEND_INTERVAL_MS = 2000;
let lastSendAt = 0;

const INSTRUCTIONS =
  '¡Hola! Soy whatsapp-mcp, tu asistente de WhatsApp en este PC (cuenta ya vinculada, sin QR). ' +
  'Puedo leer chats y enviar mensajes por dos canales: ' +
  '(1) modo app de escritorio: wa_open_app, wa_list_chats, wa_open_chat, wa_read_chat, wa_send_text, wa_send_file - controla la app real y toma el foco del escritorio unos segundos; ' +
  '(2) modo navegador en segundo plano: waweb_open, waweb_list_chats, waweb_read_chat, waweb_send_text - no roba el foco si Edge está conectado. ' +
  'Tutorial rápido: primero prepara el canal (wa_open_app o waweb_open); ' +
  'luego oriéntate con wa_list_chats o waweb_list_chats; ' +
  'para leer usa wa_read_chat (to, last); ' +
  'para enviar usa wa_send_text con dryRun:true para verificar el texto y sin dryRun para enviarlo de verdad. ' +
  'Consejos: pasa el contacto tal como aparece en WhatsApp ("@Dayanna1011" o "3028460200"); ' +
  'cada envío real queda en audit/whatsapp-mcp-audit.jsonl; hay un mínimo de 2 s entre envíos; ' +
  'pide wa_help cuando quieras este tutorial de nuevo.';

function audit(entry) {
  try {
    fs.mkdirSync(AUDIT_DIR, { recursive: true });
    fs.appendFileSync(path.join(AUDIT_DIR, 'whatsapp-mcp-audit.jsonl'), JSON.stringify({ ts: new Date().toISOString(), ...entry }) + '\n');
  } catch { /* la auditoría nunca debe tumbar la herramienta */ }
}

function runWa(args) {
  return new Promise((resolve) => {
    execFile('powershell.exe',
      ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', WA_PS1, ...args],
      { timeout: 180000, maxBuffer: 20 * 1024 * 1024, windowsHide: true },
      (err, stdout, stderr) => {
        const out = (stdout || '').trim();
        const errOut = (stderr || '').trim();
        if (err) resolve({ isError: true, text: (errOut || out || err.message).slice(0, 4000) });
        else resolve({ isError: false, text: out || '(sin salida)' });
      });
  });
}

// --- Modo navegador (segundo plano, sin robar foco) vía CLI de browse ---
const BROWSE = path.join(process.env.USERPROFILE || 'C:\\Users\\edwin', '.local', 'bin', 'browse.exe');
const WA_TAB = 'whatsapp-web';

function runBrowse(args) {
  return new Promise((resolve) => {
    execFile(BROWSE, args,
      { timeout: 180000, maxBuffer: 20 * 1024 * 1024, windowsHide: true },
      (err, stdout, stderr) => {
        const out = (stdout || '').trim();
        const errOut = (stderr || '').trim();
        if (err) return resolve({ isError: true, text: (errOut || out || err.message).slice(0, 4000) });
        // El CLI imprime "tab: N ..." y luego "Console:" con lo que logueó el script
        const idx = out.indexOf('Console:');
        const text = idx >= 0 ? out.slice(idx + 'Console:'.length).trim() : out;
        resolve({ isError: false, text: text || '(sin salida)' });
      });
  });
}

async function ensureWaTab() {
  return runBrowse(['tabs', 'new', '--id', WA_TAB, '--url', 'https://web.whatsapp.com', '--keep-open']);
}

// Ejecuta un script Playwright en la pestaña de WhatsApp Web
async function runWaWeb(script) {
  const tab = await ensureWaTab();
  if (tab.isError) return tab;
  return runBrowse(['execute', '--tab', WA_TAB, '--code', script]);
}

const jsOpenChat = (to) => `
const to = ${JSON.stringify(to)};
let search = page.locator('input[aria-label*="Buscar"], input[aria-label*="Search"]').first();
if (!(await search.isVisible().catch(() => false))) {
  // En ventana angosta con un chat abierto, el panel de lista no existe: recargar vuelve a la lista
  await page.reload({ waitUntil: 'domcontentloaded' });
  search = page.locator('input[aria-label*="Buscar"], input[aria-label*="Search"]').first();
}
await search.waitFor({ timeout: 30000 });
await search.fill(to);
// esperar a que el filtro de la lista se asiente
await page.evaluate(() => new Promise(r => setTimeout(r, 700)));
const found = await page.evaluate((to) => {
  const norm = (s) => (s || '').replace(/\\s/g, '').toLowerCase();
  const t = norm(to);
  const row = [...document.querySelectorAll('[role="row"]')].find(r => norm(r.innerText).includes(t));
  if (!row) return false;
  row.setAttribute('data-wa-target', '1');
  return true;
}, to);
if (!found) throw new Error('No se encontró el chat de ' + to + ' en los resultados');
await page.locator('[data-wa-target="1"]').click();
await page.evaluate(() => { const e = document.querySelector('[data-wa-target="1"]'); if (e) e.removeAttribute('data-wa-target'); });
const box = page.locator('footer [contenteditable="true"], footer [role="textbox"]').first();
await box.waitFor({ timeout: 20000 });
const label = await box.getAttribute('aria-label') || '';
const token = to.replace(/^@/, '').replace(/\\s/g, '');
const labelNorm = label.replace(/\\s/g, '');
const digitsTok = token.replace(/\\D/g, '');
const ok = labelNorm.toLowerCase().includes(token.toLowerCase()) || (digitsTok.length >= 6 && labelNorm.replace(/\\D/g, '').includes(digitsTok));
if (!ok) throw new Error('El chat abierto no parece ser ' + to + ' (caja: ' + label + ')');
`;

const OUTPUT_SCHEMA = {
  type: 'object',
  properties: {
    ok: { type: 'boolean', description: 'true si el comando terminó sin error' },
    output: { type: 'string', description: 'salida del comando en texto plano' }
  },
  required: ['ok', 'output']
};

const TOOLS = [
  {
    name: 'wa_help',
    title: 'Ayuda / tutorial',
    description: 'Devuelve el saludo, las capacidades y el tutorial de uso de este servidor WhatsApp MCP. Úsala cuando no sepas qué herramienta elegir.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false }
  },
  {
    name: 'wa_open_app',
    title: 'Abrir WhatsApp',
    description: 'Abre la app de WhatsApp de escritorio si no está abierta. Úsala antes de cualquier otra herramienta si la app podría estar cerrada.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false }
  },
  {
    name: 'wa_list_chats',
    title: 'Listar chats',
    description: 'Lista los chats de WhatsApp (nombre, último mensaje y hora, tal como los muestra la app). Solo lectura; úsala para orientarte antes de abrir un chat.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: true, destructiveHint: false, openWorldHint: false }
  },
  {
    name: 'wa_open_chat',
    title: 'Abrir chat',
    description: 'Abre el chat de un contacto o número en WhatsApp y verifica que sea el destinatario correcto. Usa el nombre tal como aparece en WhatsApp, p.ej. "@Dayanna1011" o "3028460200".',
    inputSchema: {
      type: 'object',
      properties: {
        to: { type: 'string', description: 'Contacto o número de teléfono, p.ej. "@Dayanna1011" o "3028460200"' }
      },
      required: ['to'],
      additionalProperties: false
    },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: false, destructiveHint: false, openWorldHint: false }
  },
  {
    name: 'wa_read_chat',
    title: 'Leer chat',
    description: 'Abre un chat y devuelve sus últimos mensajes visibles con hora y estado de entrega. Solo lectura.',
    inputSchema: {
      type: 'object',
      properties: {
        to: { type: 'string', description: 'Contacto o número del chat' },
        last: { type: 'integer', minimum: 1, maximum: 50, description: 'Cuántos mensajes devolver (default 12, máximo 50)' }
      },
      required: ['to'],
      additionalProperties: false
    },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: true, destructiveHint: false, openWorldHint: false }
  },
  {
    name: 'wa_send_text',
    title: 'Enviar mensaje',
    description: 'Envía un mensaje de texto en un chat de WhatsApp. Acción real e irreversible: usa dryRun:true para escribir el texto sin enviarlo y verificarlo antes.',
    inputSchema: {
      type: 'object',
      properties: {
        to: { type: 'string', description: 'Contacto o número destinatario' },
        text: { type: 'string', description: 'Texto a enviar' },
        dryRun: { type: 'boolean', description: 'Si es true, escribe el texto en la caja y lo borra sin enviar (default false)' }
      },
      required: ['to', 'text'],
      additionalProperties: false
    },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: false, openWorldHint: false }
  },
  {
    name: 'wa_send_file',
    title: 'Enviar archivo',
    description: 'Envía un archivo (PDF, imagen, etc.) por WhatsApp con pie de mensaje opcional. Acción real e irreversible; dryRun:true adjunta y descarta sin enviar.',
    inputSchema: {
      type: 'object',
      properties: {
        to: { type: 'string', description: 'Contacto o número destinatario' },
        path: { type: 'string', description: 'Ruta absoluta del archivo en este PC' },
        caption: { type: 'string', description: 'Pie de mensaje opcional' },
        dryRun: { type: 'boolean', description: 'Si es true, adjunta y descarta sin enviar (default false)' }
      },
      required: ['to', 'path'],
      additionalProperties: false
    },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: false, openWorldHint: false }
  },
  {
    name: 'waweb_open',
    title: 'Abrir pestaña de WhatsApp Web',
    description: 'Asegura una pestaña propia de WhatsApp Web en Edge (misma sesión, sin QR) y la deja abierta. Úsala antes de las demás waweb_*.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false }
  },
  {
    name: 'waweb_list_chats',
    title: 'Listar chats (navegador)',
    description: 'Lista chats recientes leyendo la base local de WhatsApp Web en la pestaña (funciona en segundo plano, sin robar el foco). Solo lectura.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: true, destructiveHint: false, openWorldHint: false }
  },
  {
    name: 'waweb_read_chat',
    title: 'Leer chat (navegador)',
    description: 'Abre un chat en la pestaña de WhatsApp Web y devuelve sus últimos mensajes renderizados con fecha y autor. Funciona en segundo plano. Solo lectura.',
    inputSchema: {
      type: 'object',
      properties: {
        to: { type: 'string', description: 'Contacto o número del chat, p.ej. "@Dayanna1011" o "3028460200"' },
        last: { type: 'integer', minimum: 1, maximum: 50, description: 'Cuántos mensajes devolver (default 12, máximo 50)' }
      },
      required: ['to'],
      additionalProperties: false
    },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: true, destructiveHint: false, openWorldHint: false }
  },
  {
    name: 'waweb_send_text',
    title: 'Enviar mensaje (navegador)',
    description: 'Envía un mensaje de texto desde la pestaña de WhatsApp Web en segundo plano (no roba el foco). Acción real e irreversible: usa dryRun:true para escribir y borrar sin enviar.',
    inputSchema: {
      type: 'object',
      properties: {
        to: { type: 'string', description: 'Contacto o número destinatario' },
        text: { type: 'string', description: 'Texto a enviar' },
        dryRun: { type: 'boolean', description: 'Si es true, escribe el texto y lo borra sin enviar (default false)' }
      },
      required: ['to', 'text'],
      additionalProperties: false
    },
    outputSchema: OUTPUT_SCHEMA,
    annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: false, openWorldHint: false }
  }
];

function invalid(message) {
  return { isError: true, text: message };
}

async function dispatch(name, a = {}) {
  const tool = TOOLS.find(t => t.name === name);
  if (!tool) return { unknown: true };

  const needStr = (field, hint) => {
    const v = a[field];
    if (typeof v !== 'string' || !v.trim()) return invalid(`Falta el parámetro "${field}" (string no vacío). ${hint}`);
    return null;
  };

  if (['wa_open_chat', 'wa_read_chat', 'wa_send_text', 'wa_send_file', 'waweb_read_chat', 'waweb_send_text'].includes(name)) {
    const e = needStr('to', 'Ejemplo: {"to": "@Dayanna1011"} o {"to": "3028460200"}.');
    if (e) return e;
  }
  if (name === 'wa_send_text') {
    const e = needStr('text', 'Ejemplo: {"to": "3028460200", "text": "Hola"}');
    if (e) return e;
  }
  if (name === 'wa_send_file') {
    const e = needStr('path', 'Debe ser una ruta absoluta existente, p.ej. "C:\\\\Users\\\\edwin\\\\Documents\\\\doc.pdf".');
    if (e) return e;
    if (!fs.existsSync(a.path)) return invalid(`No existe el archivo: ${a.path}. Verifica la ruta (debe ser absoluta, en este PC).`);
  }

  let args;
  let wawebRun = null;
  switch (name) {
    case 'wa_help': return { isError: false, text: INSTRUCTIONS };
    case 'wa_open_app': args = ['openapp']; break;
    case 'wa_list_chats': args = ['chats']; break;
    case 'wa_open_chat': args = ['open', '-To', a.to]; break;
    case 'wa_read_chat': {
      const n = Math.min(50, Math.max(1, Number.isInteger(a.last) ? a.last : 12));
      args = ['read', '-To', a.to, '-Last', String(n)];
      break;
    }
    case 'wa_send_text':
      args = ['send', '-To', a.to, '-Text', a.text];
      if (a.dryRun === true) args.push('-DryRun');
      break;
    case 'wa_send_file':
      args = ['file', '-To', a.to, '-Path', a.path, '-Caption', typeof a.caption === 'string' ? a.caption : ''];
      if (a.dryRun === true) args.push('-DryRun');
      break;
    case 'waweb_open': {
      const tab = await ensureWaTab();
      return tab.isError ? tab : { isError: false, text: 'Pestaña de WhatsApp Web lista.' };
    }
    case 'waweb_list_chats':
      wawebRun = runWaWeb(`
const res = await page.evaluate(async () => {
  const open = (n) => new Promise((res, rej) => { const q = indexedDB.open(n); q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const req = (q) => new Promise((res, rej) => { q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const db = await open('model-storage');
  const all = await req(db.transaction('chat', 'readonly').objectStore('chat').getAll());
  db.close();
  return all.filter(c => (c.t || 0) > 0).sort((a, b) => (b.t || 0) - (a.t || 0)).slice(0, 40)
    .map(c => ({ id: c.id, name: c.name || null, fecha: new Date((c.t || 0) * 1000).toISOString(), noLeidos: c.unreadCount || 0 }));
});
console.log(JSON.stringify(res, null, 1));
`);
      break;
    case 'waweb_read_chat': {
      const n = Math.min(50, Math.max(1, Number.isInteger(a.last) ? a.last : 12));
      wawebRun = runWaWeb(jsOpenChat(a.to) + `
if (page.waitForTimeout) { await page.waitForTimeout(900); } else { await page.evaluate(() => new Promise(r => setTimeout(r, 900))); }
const msgs = await page.evaluate((n) => {
  const els = [...document.querySelectorAll('#main .copyable-text')];
  return els.map(e => ({ pre: e.getAttribute('data-pre-plain-text') || '', texto: (e.innerText || '').replace(/\\n+/g, ' ').trim().slice(0, 500) })).slice(-n);
}, ${n});
console.log(JSON.stringify(msgs, null, 1));
`);
      break;
    }
    case 'waweb_send_text': {
      const dry = a.dryRun === true;
      const finalStep = dry
        ? "await page.keyboard.press('Control+A'); await page.keyboard.press('Backspace'); console.log('DryRun: no enviado.');"
        : "await page.keyboard.press('Enter'); console.log('Mensaje enviado a ' + " + JSON.stringify(a.to) + ");";
      wawebRun = runWaWeb(jsOpenChat(a.to) + `
const compose = page.locator('footer [contenteditable="true"], footer [role="textbox"]').first();
await compose.click();
await page.keyboard.type(${JSON.stringify(a.text)});
${finalStep}
`);
      break;
    }
  }

  const mutating = (name === 'wa_send_text' || name === 'wa_send_file' || name === 'waweb_send_text') && a.dryRun !== true;
  if (mutating) {
    const wait = MIN_SEND_INTERVAL_MS - (Date.now() - lastSendAt);
    if (wait > 0) await new Promise(r => setTimeout(r, wait));
    lastSendAt = Date.now();
  }

  const res = wawebRun ? await wawebRun : await runWa(args);
  if (mutating || a.dryRun === true) {
    audit({ tool: name, args: { to: a.to, path: a.path, caption: a.caption, dryRun: a.dryRun === true, text: typeof a.text === 'string' ? a.text.slice(0, 500) : undefined }, isError: !!res.isError, output: res.text.slice(0, 500) });
  }
  return res;
}

function respond(msg, result) {
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result }) + '\n');
}
function fail(msg, code, message) {
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, error: { code, message } }) + '\n');
}

const rl = readline.createInterface({ input: process.stdin, terminal: false });
let pending = 0;
rl.on('line', async (line) => {
  if (!line.trim()) return;
  let msg;
  try { msg = JSON.parse(line); } catch { return; }
  const { method, params } = msg;

  if (method === 'initialize') {
    respond(msg, {
      protocolVersion: (params && params.protocolVersion) || '2024-11-05',
      capabilities: { tools: { listChanged: false } },
      serverInfo: SERVER,
      instructions: INSTRUCTIONS
    });
  } else if (method === 'notifications/initialized' || method === 'initialized') {
    // notificación: sin respuesta
  } else if (method === 'ping') {
    respond(msg, {});
  } else if (method === 'tools/list') {
    respond(msg, { tools: TOOLS });
  } else if (method === 'tools/call') {
    const name = params && params.name;
    const args = (params && params.arguments) || {};
    pending++;
    try {
      const res = await dispatch(name, args);
      if (res && res.unknown) {
        fail(msg, -32602, 'Herramienta desconocida: ' + name);
      } else {
        respond(msg, {
          content: [{ type: 'text', text: res.text }],
          structuredContent: { ok: !res.isError, output: res.text },
          isError: !!res.isError
        });
      }
    } catch (e) {
      respond(msg, { content: [{ type: 'text', text: 'Error interno: ' + e.message }], isError: true });
    } finally { pending--; }
  } else if (msg.id !== undefined) {
    fail(msg, -32601, 'Método no soportado: ' + method);
  }
});
rl.on('close', () => {
  const timer = setInterval(() => { if (pending === 0) { clearInterval(timer); process.exit(0); } }, 100);
});
