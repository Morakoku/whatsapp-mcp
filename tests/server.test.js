// Pruebas de integración del servidor MCP (JSON-RPC por stdio, sin UI)
const test = require('node:test');
const assert = require('node:assert');
const { spawnSync } = require('node:child_process');
const path = require('node:path');

const SERVER = path.join(__dirname, '..', 'mcp-server.js');

function rpc(lines) {
  const input = lines.map(l => JSON.stringify(l)).join('\n') + '\n';
  const r = spawnSync(process.execPath, [SERVER], { input, encoding: 'utf8', timeout: 60000 });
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
