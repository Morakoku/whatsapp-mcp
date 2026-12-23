// Pruebas de los helpers puros usados por las herramientas waweb_* (sin navegador)
const test = require('node:test');
const assert = require('node:assert');
const {
  mimeTypeFor, parseBrowseTabs, pickWaTab, parseMessageMeta, messageDirection,
  formatMessagesText, formatChatsText, formatSearchText, maskDigits, privateAuditEntry,
  noSendBlocked, csvEscape, toCsv, timeStamp, safeJson, labelPattern
} = require('../lib');

test('mimeTypeFor: deduce el MIME por extensión', () => {
  assert.equal(mimeTypeFor('informe.PDF'), 'application/pdf');
  assert.equal(mimeTypeFor('foto.jpg'), 'image/jpeg');
  assert.equal(mimeTypeFor('datos.csv'), 'text/csv');
  assert.equal(mimeTypeFor('raro.xyz'), 'application/octet-stream');
  assert.equal(mimeTypeFor(''), 'application/octet-stream');
});

test('parseBrowseTabs: texto tipo tabla (id antes de la URL)', () => {
  const text = [
    'tab  id            url                         title',
    '12   whatsapp-web  https://web.whatsapp.com/   WhatsApp',
    '7    ejemplo       https://example.com         Ejemplo'
  ].join('\n');
  const tabs = parseBrowseTabs(text);
  assert.equal(tabs.length, 2);
  assert.deepEqual(tabs[0], { id: 'whatsapp-web', url: 'https://web.whatsapp.com/', title: 'WhatsApp', busy: false });
  assert.equal(tabs[1].id, 'ejemplo');
});

test('parseBrowseTabs: id numérico, busy y URL primero', () => {
  const tabs = parseBrowseTabs('https://web.whatsapp.com  whatsapp-web  WhatsApp  busy');
  assert.equal(tabs.length, 1);
  assert.equal(tabs[0].id, 'whatsapp-web');
  assert.equal(tabs[0].busy, true);

  const num = parseBrowseTabs('3: https://web.whatsapp.com (ocupado)');
  assert.equal(num[0].id, '3');
  assert.equal(num[0].busy, true);
});

test('parseBrowseTabs: JSON del tool tabs', () => {
  const json = JSON.stringify({ tabs: [{ tab: 3, id: 'wa', url: 'https://web.whatsapp.com', title: 'WA', busy: false }] });
  assert.deepEqual(parseBrowseTabs(json), [{ id: 'wa', url: 'https://web.whatsapp.com', title: 'WA', busy: false }]);
  assert.deepEqual(parseBrowseTabs(JSON.stringify([{ tab: 9, url: 'https://example.com' }])), [{ id: '9', url: 'https://example.com', title: '', busy: false }]);
});

test('parseBrowseTabs: vacío o basura no rompe', () => {
  assert.deepEqual(parseBrowseTabs(''), []);
  assert.deepEqual(parseBrowseTabs(null), []);
  assert.deepEqual(parseBrowseTabs('sin pestañas abiertas'), []);
  assert.deepEqual(parseBrowseTabs('{json roto'), []);
});

test('pickWaTab: elige WhatsApp Web y prefiere la pestaña no ocupada', () => {
  const tabs = [
    { id: 'a', url: 'https://web.whatsapp.com', busy: true },
    { id: 'b', url: 'https://web.whatsapp.com/', busy: false },
    { id: 'c', url: 'https://example.com', busy: false }
  ];
  assert.equal(pickWaTab(tabs).id, 'b');
  assert.equal(pickWaTab([{ id: 'a', url: 'https://web.whatsapp.com', busy: true }]).id, 'a');
  assert.equal(pickWaTab([{ id: 'c', url: 'https://example.com' }]), null);
  assert.equal(pickWaTab(null), null);
});

test('parseMessageMeta: hora, fecha y autor del data-pre-plain-text', () => {
  assert.deepEqual(parseMessageMeta('[4:04 p.m., 16/12/2026] Ana: '), { hora: '4:04 p.m.', fecha: '16/12/2026', autor: 'Ana' });
  assert.deepEqual(parseMessageMeta('[12/16/2026, 4:04 PM] John: '), { hora: '4:04 PM', fecha: '12/16/2026', autor: 'John' });
  assert.deepEqual(parseMessageMeta('[16/12/2026] Sin hora: '), { hora: null, fecha: '16/12/2026', autor: 'Sin hora' });
  assert.deepEqual(parseMessageMeta(''), { hora: null, fecha: null, autor: null });
});

test('messageDirection: data-id y clases de WhatsApp Web', () => {
  assert.equal(messageDirection({ dataId: 'true_57300@c.us_ABC' }), 'saliente');
  assert.equal(messageDirection({ dataId: 'false_57300@c.us_ABC' }), 'entrante');
  assert.equal(messageDirection({ className: 'message-out tail-in' }), 'saliente');
  assert.equal(messageDirection({ className: 'message-in' }), 'entrante');
  assert.equal(messageDirection({}), 'desconocida');
  assert.equal(messageDirection(), 'desconocida');
});

test('formatMessagesText: una línea por mensaje', () => {
  const text = formatMessagesText([
    { hora: '4:04 p.m.', de: 'Ana', texto: 'Hola\nmundo' },
    { hora: null, de: 'yo', texto: 'Qué tal' },
    { hora: '4:05 p.m.', de: null, texto: '' }
  ]);
  assert.equal(text, '[4:04 p.m.] Ana: Hola mundo\nyo: Qué tal\n[4:05 p.m.]');
  assert.equal(formatMessagesText(null), '');
});

test('formatChatsText: lista legible de chats', () => {
  const text = formatChatsText([
    { id: 'a@c.us', name: 'Ana', noLeidos: 2, fecha: '2026-12-16T10:00:00Z' },
    { id: 'b@c.us', name: null }
  ]);
  assert.equal(text, '- Ana (2 sin leer) · 2026-12-16T10:00:00Z\n- b@c.us');
  assert.equal(formatChatsText(undefined), '');
});

test('formatSearchText: coincidencias con contexto', () => {
  const text = formatSearchText({
    consulta: 'pedido', total: 1,
    coincidencias: [{ texto: 'Tu pedido llegó', antes: 'Hola', despues: 'Gracias' }]
  });
  assert.match(text, /1 coincidencia\(s\) para "pedido"/);
  assert.match(text, /1\. Tu pedido llegó/);
  assert.match(text, /…Hola/);
  assert.match(text, /Gracias…/);
  assert.equal(formatSearchText({}), '');
});

test('maskDigits: enmascara números conservando los últimos 4', () => {
  assert.equal(maskDigits('573001112222'), '********2222');
  assert.equal(maskDigits('+57 300 111 2222'), '+********2222');
  assert.equal(maskDigits('hola 123'), 'hola 123');
  assert.equal(maskDigits('16/12/2026'), '16/12/2026');
  assert.equal(maskDigits(null), '');
});

test('privateAuditEntry: enmascara campos sensibles y respeta el resto', () => {
  const entry = { tool: 'wa_send_text', to: '+573001112222', text: 'llama al 3001112222', output: 'ok', isError: false, ts: '2026-12-16T10:00:00.000Z' };
  const masked = privateAuditEntry(entry);
  assert.equal(masked.to, '+********2222');
  assert.equal(masked.text, '[oculto: 19 caracteres]');
  assert.equal(masked.output, '[oculto: 2 caracteres]');
  assert.equal(privateAuditEntry({ to: 'Ana Ruiz' }).to, '[oculto: 8 caracteres]');
  assert.equal(masked.ts, entry.ts);
  assert.equal(masked.tool, 'wa_send_text');
  assert.equal(entry.to, '+573001112222'); // no muta el original
});

test('noSendBlocked: acepta las variantes habituales', () => {
  for (const v of ['1', 'true', 'YES', ' on ']) assert.equal(noSendBlocked({ WA_NO_SEND: v }), true, v);
  for (const v of ['', '0', 'false', 'off', undefined]) assert.equal(noSendBlocked({ WA_NO_SEND: v }), false, String(v));
  assert.equal(noSendBlocked({}), false);
});

test('csvEscape/toCsv: CSV con comillas y saltos de línea', () => {
  assert.equal(csvEscape('simple'), 'simple');
  assert.equal(csvEscape('a,b'), '"a,b"');
  assert.equal(csvEscape('di "hola"'), '"di ""hola"""');
  assert.equal(csvEscape('linea1\nlinea2'), '"linea1\nlinea2"');
  assert.equal(csvEscape(null), '');

  const csv = toCsv([{ id: '1', name: 'Ana, la jefa' }, { id: '2', name: 'Bob' }], ['id', 'name']);
  assert.equal(csv, 'id,name\r\n1,"Ana, la jefa"\r\n2,Bob');
  assert.equal(toCsv([], ['a']), 'a');
});

test('timeStamp: marca compacta para nombres de archivo', () => {
  assert.equal(timeStamp(new Date(2026, 11, 16, 9, 5, 7)), '20261216-090507');
});

test('safeJson: parsea o devuelve el fallback', () => {
  assert.deepEqual(safeJson('{"a":1}'), { a: 1 });
  assert.equal(safeJson('no json', 'x'), 'x');
  assert.equal(safeJson(null), null);
});

test('labelPattern: etiquetas de i18n escapadas para regex', () => {
  assert.equal(labelPattern('attach', 'es'), 'Adjuntar|Adjuntar archivo');
  assert.equal(labelPattern('send', 'en'), 'Send');
  const all = labelPattern('document', null);
  assert.ok(all.includes('Documento') && all.includes('Document'));
});
