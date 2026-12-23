// Que un mensaje no llegue a quien no toca: nombre exacto, una operación a la vez y
// envíos bloqueados si las reglas no se pueden leer.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const vm = require('node:vm');
const { spawnSync } = require('node:child_process');
const { sameRecipient, sameOptOut } = require('../lib');

const ROOT = path.join(__dirname, '..');
const read = (f) => fs.readFileSync(path.join(ROOT, f), 'utf8').replace(/\r\n/g, '\n');

test('sameRecipient cumple los casos compartidos con Rust y wa.ps1', () => {
  for (const [name, target, expected] of JSON.parse(read('tests/fixtures/recipients.json')).sameRecipient) {
    assert.equal(sameRecipient(name, target), expected, `${name} / ${target}`);
  }
});

// Scripts de apertura de chat de los dos motores, sacados de su código fuente.
function openChatScripts() {
  const js = read('mcp-server.js');
  const start = js.indexOf('const jsOpenChat = ');
  const src = js.slice(start, js.indexOf('\n`;', start) + 3);
  const rs = read('rust/src/web.rs');
  const from = rs.indexOf('r#"', rs.indexOf('pub fn js_open_chat')) + 3;
  const tpl = rs.slice(from, rs.indexOf('"#;', from));
  return {
    js: vm.runInNewContext(src + '\njsOpenChat', { sameRecipient }),
    rust: (to) => tpl.split('__SAME__').join(sameRecipient.toString()).replace('__TO__', () => JSON.stringify(to))
  };
}

test('web.rs lleva una copia idéntica de sameRecipient', () => {
  assert.ok(read('rust/src/web.rs').includes('r#"' + sameRecipient.toString().replace(/\r\n/g, '\n') + '"#'));
});

// Página simulada: `labels` son los nombres que va mostrando la caja de mensaje.
async function openChat(script, { rows, labels, header = '' }) {
  let clicked = null;
  let polls = 0;
  const els = rows.map(([title, msg]) => ({
    innerText: `${title}\n4:15 PM\n${msg || ''}`,
    querySelector: () => null,
    setAttribute() { clicked = title; }
  }));
  const document = {
    querySelectorAll: () => els,
    querySelector: (sel) => (sel === '#main header' ? { querySelectorAll: () => [], innerText: header } : null)
  };
  const locator = {
    first() { return this; },
    isVisible: async () => true, waitFor: async () => {}, fill: async () => {}, click: async () => {},
    getAttribute: async () => labels[Math.min(polls++, labels.length - 1)]
  };
  const page = {
    getByRole: () => ({ first: () => ({ isVisible: async () => false }) }),
    locator: () => locator,
    reload: async () => {},
    evaluate: async (fn, arg) => vm.runInNewContext(`(${fn})`, { document, Promise, setTimeout: (f) => setImmediate(f) })(arg)
  };
  const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
  await new AsyncFunction('page', script)(page);
  return clicked;
}

for (const [engine, script] of Object.entries(openChatScripts())) {
  test(`abrir chat en la web solo acepta el nombre exacto (${engine})`, async () => {
    const rows = [['Mariana'], ['Beto', 'Ana'], ['Ana Ruiz'], ['Ana']];
    assert.equal(await openChat(script('ana'), { rows, labels: ['Type a message to Ana'] }), 'Ana');
    // Sin nadie que se llame así no se abre ninguno, y se dice cuáles hay.
    await assert.rejects(openChat(script('Ana'), { rows: rows.slice(0, 3), labels: [''] }), /nombre exacto.*Mariana, Beto, Ana Ruiz/);
    // Espera si aún se ve el chat anterior; no sigue si nunca cambia.
    assert.equal(await openChat(script('Ana'), { rows, labels: ['Type a message to Beto', 'Type a message to Ana'] }), 'Ana');
    await assert.rejects(openChat(script('Ana'), { rows, labels: ['Escribe un mensaje a Mariana'] }), /no parece ser Ana/);
    // La caja no nombra a nadie: vale la cabecera, y sin ninguna de las dos no se sigue.
    assert.equal(await openChat(script('Ana'), { rows, labels: ['Escribe un mensaje'], header: 'Ana\nen línea' }), 'Ana');
    await assert.rejects(openChat(script('Ana'), { rows, labels: ['Escribe un mensaje'] }), /no parece ser Ana/);
  });
}

// Copia del servidor en una carpeta temporal, para no tocar la configuración real.
function serverCopy() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'wa-server-'));
  for (const f of fs.readdirSync(ROOT)) if (/\.js$|^package\.json$/.test(f)) fs.copyFileSync(path.join(ROOT, f), path.join(dir, f));
  return dir;
}
function call(dir, calls) {
  const input = calls.map(([name, args], i) => JSON.stringify({ jsonrpc: '2.0', id: i + 1, method: 'tools/call', params: { name, arguments: args } })).join('\n') + '\n';
  const r = spawnSync(process.execPath, [path.join(dir, 'mcp-server.js')], { input, cwd: dir, encoding: 'utf8', timeout: 60000, env: { ...process.env, BROWSE_BIN: process.execPath } });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim().split('\n').map(l => JSON.parse(l)).filter(o => o.id).map(o => o.result);
}

test('las operaciones web no se solapan', () => {
  const dir = serverCopy();
  try {
    fs.writeFileSync(path.join(dir, 'tabs'), "console.log(JSON.stringify([{ id: 'wa', url: 'https://web.whatsapp.com/', title: 'WhatsApp' }]))");
    // Falla si otra ejecución sigue en marcha.
    fs.writeFileSync(path.join(dir, 'execute'), "const fs = require('fs'); fs.writeFileSync('busy', '', { flag: 'wx' }); setTimeout(() => { fs.unlinkSync('busy'); console.log('[]'); }, 150);");
    const res = call(dir, [1, 2, 3, 4].map(() => ['waweb_read_chat', { to: 'Ana' }]));
    assert.equal(res.length, 4);
    for (const r of res) assert.equal(r.isError, false, r.content[0].text);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('una configuración dañada bloquea los envíos reales', () => {
  const dir = serverCopy();
  try {
    const send = () => call(dir, [['waweb_send_text', { to: 'Ana', text: 'hola', confirm: true }]])[0];
    for (const bad of ['{"allowlist":["Beto"', '[]', '{"allowlist":"Beto"}', '{"allowlist":[3001112233]}']) {
      fs.writeFileSync(path.join(dir, 'wa-config.json'), bad);
      assert.match(send().content[0].text, /No se envía nada: wa-config\.json ilegible/, bad);
    }
    // Legible (aunque lleve BOM): se aplica la lista blanca.
    fs.writeFileSync(path.join(dir, 'wa-config.json'), '\uFEFF{"allowlist":["Beto"]}');
    assert.match(send().content[0].text, /lista blanca/);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('sameOptOut cumple los casos compartidos con Rust', () => {
  for (const [listed, to, expected] of JSON.parse(read('tests/fixtures/recipients.json')).optOut) {
    assert.equal(sameOptOut(listed, to), expected, `${listed} / ${to}`);
  }
});

test('quien pidió no recibir mensajes no recibe ninguno', () => {
  const dir = serverCopy();
  const file = path.join(dir, 'audit', 'wa-optout.json');
  const text = (r) => r.content[0].text;
  const to = '3001112233';
  try {
    fs.mkdirSync(path.join(dir, 'media'), { recursive: true });
    fs.writeFileSync(path.join(dir, 'media', 'doc.txt'), 'x');
    const [add, dup, list] = call(dir, [['wa_optout_add', { contact: '+57 300 111 2233' }], ['wa_optout_add', { contact: to }], ['wa_optout_list', {}]]);
    assert.equal(JSON.parse(text(add)).added, true);
    assert.equal(JSON.parse(text(dup)).added, false);
    assert.deepEqual(JSON.parse(text(list)).contacts, ['+573001112233']);

    // Todas las herramientas de envío.
    const doc = path.join(dir, 'media', 'doc.txt');
    const sends = [['wa_send_text', { text: 'hola' }], ['wa_send_file', { path: doc }], ['waweb_send_text', { text: 'hola' }], ['waweb_send_file', { path: doc }], ['waweb_reply', { text: 'hola' }]];
    for (const r of call(dir, sends.map(([n, a]) => [n, { to, confirm: true, ...a }]))) {
      assert.equal(r.isError, true);
      assert.match(text(r), /pidió no recibir mensajes/);
    }

    // Las campañas lo excluyen, por número o por nombre.
    call(dir, [['wa_optout_add', { contact: 'María José' }]]);
    const lastInboundAt = new Date(Date.now() - 40 * 86400000).toISOString();
    const clients = [{ name: 'Ana', contact: to, lastInboundAt }, { name: 'Maria Jose', contact: '3005556677', lastInboundAt }, { name: 'Beto', contact: '3009998877', lastInboundAt }];
    const plan = JSON.parse(text(call(dir, [['wa_campaign_plan', { clients }]])[0]));
    assert.deepEqual(plan.rejected.map(r => r.reason), ['opt-out', 'opt-out']);

    // Lista dañada: no se envía, no se planifica y no se sobrescribe.
    for (const bad of ['["300', '{}', 'null', '[3001112233]', '']) {
      fs.writeFileSync(file, bad);
      const res = call(dir, [['waweb_send_text', { to: 'Ana', text: 'hola', confirm: true }], ['wa_campaign_plan', { clients }], ['wa_optout_add', { contact: 'Ana' }], ['wa_optout_list', {}]]);
      for (const r of res) { assert.equal(r.isError, true, bad); assert.match(text(r), /wa-optout\.json ilegible/, bad); }
      assert.equal(fs.readFileSync(file, 'utf8'), bad);
    }
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('la ficha une nombre y número, y quitar de la lista exige confirmar', () => {
  const dir = serverCopy();
  const text = (r) => r.content[0].text;
  try {
    fs.mkdirSync(path.join(dir, 'audit'), { recursive: true });
    fs.writeFileSync(path.join(dir, 'audit', 'wa-clients.json'), JSON.stringify([{ name: 'Ana Ruiz', number: '3001112233' }]));
    const send = ['waweb_send_text', { to: 'Ana Ruiz', text: 'hola', confirm: true }];
    call(dir, [['wa_optout_add', { contact: '3001112233' }]]);
    const [blocked] = call(dir, [send]);
    const [noConfirm] = call(dir, [['wa_optout_remove', { contact: '3001112233' }]]);
    const [removed] = call(dir, [['wa_optout_remove', { contact: '3001112233', confirm: true }]]);
    const [list] = call(dir, [['wa_optout_list', {}]]);
    assert.match(text(blocked), /pidió no recibir mensajes/);
    assert.equal(noConfirm.isError, true);
    assert.equal(removed.isError, false, text(removed));
    assert.deepEqual(JSON.parse(text(list)).contacts, []);
    fs.writeFileSync(path.join(dir, 'audit', 'wa-clients.json'), '{');
    assert.match(text(call(dir, [send])[0]), /wa-clients\.json ilegible/);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('solo se envían archivos de carpetas permitidas y solo lectura no envía', () => {
  const dir = serverCopy();
  const text = (r) => r.content[0].text;
  const config = (c) => fs.writeFileSync(path.join(dir, 'wa-config.json'), JSON.stringify(c));
  const file = (allowlist) => { config(allowlist); return text(call(dir, [['waweb_send_file', { to: 'Ana', path: path.join(dir, 'fuera.txt'), confirm: true }]])[0]); };
  try {
    fs.writeFileSync(path.join(dir, 'fuera.txt'), 'x');
    // La lista blanca corta el envío después de comprobar la carpeta.
    assert.match(file({ allowlist: ['Beto'] }), /carpeta permitida/);
    assert.match(file({ allowlist: ['Beto'], allowedRoots: ['*'] }), /lista blanca/);
    assert.match(file({ allowlist: ['Beto'], allowedRoots: [dir] }), /lista blanca/);
    config({ readOnly: true });
    assert.match(text(call(dir, [['waweb_send_text', { to: 'Ana', text: 'hola', dryRun: true }]])[0]), /solo lectura/);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});
