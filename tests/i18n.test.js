// Pruebas de la capa i18n (etiquetas de UI de WhatsApp en ES/EN, sin navegador)
const test = require('node:test');
const assert = require('node:assert');
const { labels, matchLabel, detectLang, prefixesMessageBox, toString } = require('../i18n');

const KEYS = [
  'search', 'attach', 'document', 'photo', 'send', 'addCaption',
  'messageBox', 'chats', 'back', 'open', 'file_name', 'you',
];

test('labels: cubre todas las claves requeridas en ES y EN', () => {
  for (const key of KEYS) {
    const es = labels(key, 'es');
    const en = labels(key, 'en');
    assert.ok(Array.isArray(es) && es.length > 0, `${key} sin etiquetas ES`);
    assert.ok(Array.isArray(en) && en.length > 0, `${key} sin etiquetas EN`);
    for (const label of [...es, ...en]) assert.equal(typeof label, 'string');
  }
});

test('labels: devuelve las etiquetas por idioma', () => {
  assert.deepStrictEqual(labels('search', 'es'), ['Buscar un chat o iniciar uno nuevo', 'Buscar']);
  assert.deepStrictEqual(labels('search', 'en'), ['Search or start a new chat', 'Search']);
  assert.ok(labels('send', 'es').includes('Enviar'));
  assert.ok(labels('send', 'en').includes('Send'));
});

test('labels: acepta mayúsculas y variantes regionales, y copia el arreglo', () => {
  assert.deepStrictEqual(labels('back', 'ES'), ['Volver', 'Atrás']);
  assert.deepStrictEqual(labels('back', 'en-US'), ['Back']);
  const all = labels('send');
  assert.ok(all.includes('Enviar') && all.includes('Send'));
  labels('send', 'es').push('mutado');
  assert.deepStrictEqual(labels('send', 'es'), ['Enviar']);
  assert.throws(() => labels('send', 'fr'), /idioma no soportado/);
});

test('matchLabel: coincide en ES y EN sin distinguir mayúsculas', () => {
  assert.equal(matchLabel('Buscar un chat o iniciar uno nuevo', 'search'), true);
  assert.equal(matchLabel('BUSCAR', 'search'), true);
  assert.equal(matchLabel('Search or start a new chat', 'search'), true);
  assert.equal(matchLabel('Adjuntar archivo', 'attach'), true);
  assert.equal(matchLabel('Attach file', 'attach'), true);
  assert.equal(matchLabel('Escribir un mensaje', 'messageBox'), true);
  assert.equal(matchLabel('Type a message', 'messageBox'), true);
  assert.equal(matchLabel('Tú: hola', 'you'), true);
  assert.equal(matchLabel('You: hello', 'you'), true);
});

test('matchLabel: no coincide con texto ajeno o inválido', () => {
  assert.equal(matchLabel('hola mundo', 'search'), false);
  assert.equal(matchLabel('', 'search'), false);
  assert.equal(matchLabel(null, 'search'), false);
  assert.equal(matchLabel(42, 'search'), false);
});

test('detectLang: detecta textos en español', () => {
  assert.equal(detectLang('Buscar un chat o iniciar uno nuevo'), 'es');
  assert.equal(detectLang('Escribir un mensaje'), 'es');
  assert.equal(detectLang('Enviar documento adjunto'), 'es');
  assert.equal(detectLang('Chats sin leer'), 'es');
});

test('detectLang: detecta textos en inglés', () => {
  assert.equal(detectLang('Search or start a new chat'), 'en');
  assert.equal(detectLang('Type a message'), 'en');
  assert.equal(detectLang('Send document attached'), 'en');
  assert.equal(detectLang('Attach a photo'), 'en');
});

test('detectLang: sin señal clara devuelve null', () => {
  assert.equal(detectLang(''), null);
  assert.equal(detectLang('   '), null);
  assert.equal(detectLang('123 456'), null);
  assert.equal(detectLang(null), null);
  assert.equal(detectLang(42), null);
  // "document" no debe contar como "documento" ni al revés
  assert.equal(detectLang('document'), 'en');
  assert.equal(detectLang('documento'), 'es');
});

test('prefixesMessageBox: prefijos de la caja de mensaje por idioma', () => {
  assert.ok(prefixesMessageBox('es').includes('Escribir un mensaje'));
  assert.ok(prefixesMessageBox('en').includes('Type a message'));
  assert.ok(!prefixesMessageBox('en').includes('Escribir un mensaje'));
  const all = prefixesMessageBox(null);
  assert.ok(all.includes('Escribir un mensaje') && all.includes('Type a message'));
});

test('clave desconocida: lanza un error claro', () => {
  assert.throws(() => labels('no_existe', 'es'), /clave desconocida "no_existe"/);
  assert.throws(() => labels('no_existe', 'es'), /Claves disponibles:/);
  assert.throws(() => matchLabel('hola', 'no_existe'), /clave desconocida/);
});

test('toString: volcado de depuración con todas las claves', () => {
  const dump = toString();
  for (const key of KEYS) assert.ok(dump.includes(key), `falta ${key} en el volcado`);
});
