// Pruebas de integración del servidor MCP (JSON-RPC por stdio, sin UI)
const test = require('node:test');
const assert = require('node:assert');
const { spawnSync } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');

const SERVER = path.join(__dirname, '..', 'mcp-server.js');

function rpc(lines, env = {}, spawnOpts = {}) {
  const input = lines.map(l => JSON.stringify(l)).join('\n') + '\n';
  const r = spawnSync(process.execPath, [SERVER], { input, encoding: 'utf8', timeout: 60000, env: { ...process.env, ...env }, ...spawnOpts });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim().split('\n').filter(Boolean).map(l => JSON.parse(l));
}

const init = (id = 1, version = '2024-11-05') => ({ jsonrpc: '2.0', id, method: 'initialize', params: { protocolVersion: version } });

test('initialize responde con serverInfo y capacidades', () => {
  const [res] = rpc([init()]);
  assert.equal(res.result.serverInfo.name, 'whatsapp-mcp');
  assert.equal(res.result.protocolVersion, '2024-11-05');
  assert.ok(res.result.capabilities.tools);
  assert.ok(res.result.capabilities.resources);
  assert.ok(res.result.capabilities.prompts);
  assert.ok(typeof res.result.instructions === 'string' && res.result.instructions.length > 20);
});

test('acepta un BOM delante de la primera petición', () => {
  const r = spawnSync(process.execPath, [SERVER], { input: '\uFEFF' + JSON.stringify(init()) + '\n', encoding: 'utf8', timeout: 60000 });
  assert.equal(JSON.parse(r.stdout).result.serverInfo.name, 'whatsapp-mcp');
});

test('initialize negocia a una versión soportada si la pedida no existe', () => {
  const [res] = rpc([init(1, '1.0.0')]);
  assert.equal(res.result.protocolVersion, '2025-06-18');
});

test('tools/list incluye las herramientas principales con schema y anotaciones', () => {
  const [, res] = rpc([init(), { jsonrpc: '2.0', id: 2, method: 'tools/list' }]);
  const names = res.result.tools.map(t => t.name);
  for (const n of ['wa_help', 'wa_status', 'wa_list_chats', 'wa_search_chats', 'wa_send_text', 'wa_send_file', 'waweb_send_text', 'wa_campaign_plan']) {
    assert.ok(names.includes(n), `falta ${n}`);
  }
  for (const t of res.result.tools) {
    assert.ok(t.inputSchema, t.name);
    assert.ok(t.annotations, t.name);
    assert.ok(t.description && t.description.length > 10, t.name);
  }
});

test('tools/list incluye las herramientas waweb nuevas y sus parámetros', () => {
  const [, res] = rpc([init(), { jsonrpc: '2.0', id: 2, method: 'tools/list' }]);
  const tools = new Map(res.result.tools.map(t => [t.name, t]));
  for (const n of ['waweb_send_file', 'waweb_search_messages', 'waweb_reply', 'waweb_mark_read', 'waweb_download_media', 'waweb_export_contacts', 'waweb_status']) {
    assert.ok(tools.has(n), `falta ${n}`);
  }
  const read = tools.get('waweb_read_chat').inputSchema.properties;
  assert.ok(read.offset, 'waweb_read_chat debe aceptar offset');
  assert.deepEqual(read.response_format.enum, ['json', 'text']);
  const search = tools.get('waweb_search_messages').inputSchema;
  assert.deepEqual(search.required, ['to', 'query']);
  assert.equal(tools.get('waweb_send_file').inputSchema.properties.dryRun.type, 'boolean');
  assert.equal(tools.get('waweb_export_contacts').inputSchema.properties.outputDir.enum.join(','), 'audit,media');
});

test('WA_NO_SEND=1 bloquea los envíos reales sin tocar WhatsApp', () => {
  const [, res] = rpc([
    init(),
    { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'wa_send_text', arguments: { to: '3000000000', text: 'hola', confirm: true } } }
  ], { WA_NO_SEND: '1' });
  assert.equal(res.result.isError, true);
  assert.match(res.result.content[0].text, /no-send|WA_NO_SEND/);
  assert.equal(res.result.structuredContent.code, 'WA_NO_SEND');
});

test('--no-send en argv equivale a WA_NO_SEND=1', () => {
  const input = [init(), { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'waweb_reply', arguments: { to: '3000000000', text: 'hola', confirm: true } } }]
    .map(l => JSON.stringify(l)).join('\n') + '\n';
  const r = spawnSync(process.execPath, [SERVER, '--no-send'], { input, encoding: 'utf8', timeout: 60000, env: { ...process.env, WA_NO_SEND: '' } });
  assert.equal(r.status, 0, r.stderr);
  const res = r.stdout.trim().split('\n').filter(Boolean).map(l => JSON.parse(l))[1];
  assert.equal(res.result.isError, true);
  assert.match(res.result.content[0].text, /no-send/);
});

test('waweb_send_file valida la ruta antes de abrir el navegador', () => {
  const [, res] = rpc([init(), { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'waweb_send_file', arguments: { to: '3000000000' } } }]);
  assert.equal(res.result.isError, true);
  assert.match(res.result.content[0].text, /Falta el parámetro "path"/);
});

test('waweb_reply sin confirmación no envía nada', () => {
  const [, res] = rpc([init(), { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'waweb_reply', arguments: { to: '3000000000', text: 'hola' } } }]);
  assert.equal(res.result.isError, true);
  assert.match(res.result.content[0].text, /Envío bloqueado/);
});

test('waweb_search_messages exige query', () => {
  const [, res] = rpc([init(), { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'waweb_search_messages', arguments: { to: '3000000000' } } }]);
  assert.equal(res.result.isError, true);
  assert.match(res.result.content[0].text, /Falta el parámetro "query"/);
});

test('método desconocido -> -32601 y herramienta desconocida -> -32602', () => {
  const out = rpc([
    init(),
    { jsonrpc: '2.0', id: 2, method: 'no/existe' },
    { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'no_existe', arguments: {} } }
  ]);
  assert.equal(out[1].error.code, -32601);
  assert.equal(out[2].error.code, -32602);
});

test('JSON inválido -> -32700 con id null', () => {
  const r = spawnSync(process.execPath, [SERVER], { input: 'esto no es json\n', encoding: 'utf8', timeout: 30000 });
  const res = JSON.parse(r.stdout.trim().split('\n')[0]);
  assert.equal(res.error.code, -32700);
  assert.equal(res.id, null);
});

test('notificación sin id no recibe respuesta', () => {
  const out = rpc([init(), { jsonrpc: '2.0', method: 'notifications/initialized' }]);
  assert.equal(out.length, 1);
});

test('prompts/list y prompts/get funcionan', () => {
  const out = rpc([
    init(),
    { jsonrpc: '2.0', id: 2, method: 'prompts/list' },
    { jsonrpc: '2.0', id: 3, method: 'prompts/get', params: { name: 'resumir_chat', arguments: { to: '3000000000' } } }
  ]);
  const names = out[1].result.prompts.map(p => p.name);
  assert.ok(names.includes('resumir_chat'));
  assert.ok(names.includes('reactivar_clientes'));
  assert.equal(out[2].result.messages.length, 1);
});

test('resources/read solo sirve documentos publicados (no rutas arbitrarias)', () => {
  const [, list] = rpc([init(), { jsonrpc: '2.0', id: 2, method: 'resources/list' }]);
  const readme = list.result.resources.find(r => r.name === 'README.md');
  assert.ok(readme, 'README.md debe estar en resources/list');

  const out = rpc([
    init(),
    { jsonrpc: '2.0', id: 2, method: 'resources/read', params: { uri: readme.uri } },
    { jsonrpc: '2.0', id: 3, method: 'resources/read', params: { uri: 'file:///C:/Windows/win.ini' } }
  ]);
  assert.ok(out[1].result.contents[0].text.length > 100);
  assert.equal(out[2].error.code, -32602);
});

test('falta un parámetro obligatorio -> resultado isError accionable', () => {
  const [, res] = rpc([init(), { jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'wa_send_text', arguments: { to: '3000000000' } } }]);
  assert.equal(res.result.isError, true);
  assert.match(res.result.content[0].text, /Falta el parámetro "text"/);
  assert.equal(res.result.structuredContent.ok, false);
});

// --- Integración con un `browse` simulado: valida que cada script generado compile ---
const FAKE_TABS = `const args = process.argv.slice(2);
if (args[0] === 'tabs' && args.includes('new')) process.stdout.write('whatsapp-web  https://web.whatsapp.com  WhatsApp\\n');
else if (args[0] === 'tabs') process.stdout.write('12  whatsapp-web  https://web.whatsapp.com   WhatsApp\\n');
else process.stdout.write('[]');
`;

const FAKE_STATUS = `process.stdout.write(JSON.stringify({ connected: true, browser: 'fake' }));`;

const FAKE_EXECUTE = `const fs = require('fs');
const args = process.argv.slice(2);
let code = '';
const i = args.indexOf('--code');
if (i >= 0) code = args[i + 1] || '';
else if (args.includes('--file')) code = fs.readFileSync(0, 'utf8');
try {
  // Compila sin ejecutar, con los globals que ofrece el runner de browse.
  new Function('page', 'browse', 'state', 'console', 'Buffer', 'setTimeout', 'clearTimeout', '"use strict"; return (async () => {\\n' + code + '\\n});');
} catch (e) {
  process.stderr.write('SYNTAX ERROR: ' + e.message + '\\n--- CODE ---\\n' + code + '\\n--- END ---');
  process.exit(1);
}
process.stdout.write('tab: whatsapp-web\\nConsole:\\n[]\\n');
`;

test('las herramientas waweb generan scripts de navegador válidos (browse simulado)', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'wa-fake-browse-'));
  fs.writeFileSync(path.join(dir, 'tabs'), FAKE_TABS);
  fs.writeFileSync(path.join(dir, 'status'), FAKE_STATUS);
  fs.writeFileSync(path.join(dir, 'execute'), FAKE_EXECUTE);
  fs.mkdirSync(path.join(dir, 'Documents'));
  const file = path.join(dir, 'Documents', 'documento de prueba.pdf');
  // ~20 KB: el base64 supera el umbral y fuerza el paso del script por stdin (--file -).
  fs.writeFileSync(file, Buffer.alloc(20000, 120));

  const auditDir = path.join(__dirname, '..', 'audit');
  const auditFile = path.join(auditDir, 'whatsapp-mcp-audit.jsonl');
  const before = fs.existsSync(auditFile) ? fs.readFileSync(auditFile) : null;
  const known = new Set(fs.existsSync(auditDir) ? fs.readdirSync(auditDir) : []);
  try {
    const calls = [
      ['waweb_open', {}],
      ['waweb_status', {}],
      ['waweb_list_chats', { limit: 5, offset: 0 }],
      ['waweb_read_chat', { to: '3000000000', last: 5, offset: 1, response_format: 'text' }],
      ['waweb_search_messages', { to: '3000000000', query: 'pedido', response_format: 'json' }],
      ['waweb_mark_read', { to: '3000000000' }],
      ['waweb_download_media', { to: '3000000000' }],
      ['waweb_send_text', { to: '3000000000', text: 'hola', dryRun: true }],
      ['waweb_send_file', { to: '3000000000', path: file, caption: 'adjunto', dryRun: true }],
      ['waweb_reply', { to: '3000000000', text: 'respuesta', dryRun: true }],
      ['waweb_export_contacts', { limit: 10 }]
    ];
    const out = rpc(
      [init(), ...calls.map(([name, args], i) => ({ jsonrpc: '2.0', id: i + 2, method: 'tools/call', params: { name, arguments: args } }))],
      { BROWSE_BIN: process.execPath, HOME: dir, USERPROFILE: dir },
      { cwd: dir }
    );
    const byId = new Map(out.map(o => [o.id, o]));
    calls.forEach(([name], i) => {
      const res = byId.get(i + 2).result;
      assert.equal(res.isError, false, `${name}: ${res.content && res.content[0].text}`);
    });
  } finally {
    if (before === null) { if (fs.existsSync(auditFile)) fs.unlinkSync(auditFile); }
    else fs.writeFileSync(auditFile, before);
    if (fs.existsSync(auditDir)) {
      for (const f of fs.readdirSync(auditDir)) if (!known.has(f)) fs.unlinkSync(path.join(auditDir, f));
    }
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
