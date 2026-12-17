// Pruebas de las utilidades puras (sin UI)
const test = require('node:test');
const assert = require('node:assert');
const path = require('node:path');
const { normalizeTo, clampInt, errorCodeFor, withCode, validFilePath, cleanChatLine, truncate } = require('../lib');

test('normalizeTo: recorta, colapsa espacios y compacta números', () => {
  assert.equal(normalizeTo('  @Dayanna1011  '), '@Dayanna1011');
  assert.equal(normalizeTo('+57   300   000 0000'), '+573000000000');
  assert.equal(normalizeTo('Coco   Gorros'), 'Coco Gorros');
  assert.equal(normalizeTo(null), '');
  assert.equal(normalizeTo(42), '');
});

test('clampInt: acota y usa default', () => {
  assert.equal(clampInt(undefined, { min: 1, max: 50, def: 12 }), 12);
  assert.equal(clampInt(0, { min: 1, max: 50, def: 12 }), 1);
  assert.equal(clampInt(999, { min: 1, max: 50, def: 12 }), 50);
  assert.equal(clampInt('7', { min: 1, max: 50, def: 12 }), 7);
  assert.equal(clampInt('no', { min: 1, max: 50, def: 12 }), 12);
});

test('errorCodeFor: mapea errores conocidos', () => {
  assert.equal(errorCodeFor('Ventana de WhatsApp no encontrada'), 'WA_APP_NOT_OPEN');
  assert.equal(errorCodeFor('El chat abierto no parece ser X'), 'WA_CHAT_MISMATCH');
  assert.equal(errorCodeFor('No se encontró el chat de X'), 'WA_CHAT_NOT_FOUND');
  assert.equal(errorCodeFor('No existe el archivo: C:/x.pdf'), 'WA_FILE_NOT_FOUND');
  assert.equal(errorCodeFor('TimeoutError: timed out after 20000 ms'), 'WA_TIMEOUT');
  assert.equal(errorCodeFor('The paired browser isn\'t connected right now'), 'WA_BROWSER_NOT_CONNECTED');
  assert.equal(errorCodeFor('Falta el parámetro "to"'), 'WA_PARAM_MISSING');
  assert.equal(errorCodeFor('algo raro'), 'WA_ERROR');
});

test('withCode: agrega código estable una sola vez', () => {
  const r = withCode({ isError: true, text: 'No existe el archivo: C:/x.pdf' });
  assert.equal(r.code, 'WA_FILE_NOT_FOUND');
  assert.ok(r.text.startsWith('[WA_FILE_NOT_FOUND]'));
  const r2 = withCode(r);
  assert.equal(r2.text, r.text);
  assert.equal(withCode({ isError: false, text: 'ok' }).code, undefined);
});

test('validFilePath: valida existencia y tipo', () => {
  assert.equal(validFilePath('').ok, false);
  assert.equal(validFilePath('relativo.txt').ok, false);
  assert.equal(validFilePath(path.join(__dirname, 'no-existe-12345.pdf')).ok, false);
  const ok = validFilePath(__filename);
  assert.equal(ok.ok, true);
  assert.ok(ok.size > 0);
});

test('cleanChatLine: limpia prefijos y hora final', () => {
  assert.equal(cleanChatLine('1 unread message Juan 4:15 PM hola'), 'Juan 4:15 PM hola');
  assert.equal(cleanChatLine('View status Carlos 2:49 PM Me avisa'), 'Carlos 2:49 PM Me avisa');
  assert.equal(cleanChatLine('2 mensajes no leídos Ana 9:05 a.m. ¿hola?'), 'Ana 9:05 a.m. ¿hola?');
  assert.equal(cleanChatLine('+57 300 111 2222 10:05 AM último'), '+57 300 111 2222 10:05 AM último');
  assert.equal(cleanChatLine('Pinned chat'), 'Pinned chat');
});

test('truncate: corta textos largos', () => {
  assert.equal(truncate('abcdef', 3), 'abc…');
  assert.equal(truncate('abc', 10), 'abc');
});
