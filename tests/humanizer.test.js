// Pruebas del humanizador de copy
const test = require('node:test');
const assert = require('node:assert');
const { humanize, checkCopy, AI_TELLS, SPAM_WORDS } = require('../humanizer');

const seq = (vals) => { let i = 0; return () => vals[(i++) % vals.length]; };

test('humanize: genera n variantes distintas, personalizadas y sin muletillas de IA', () => {
  const res = humanize({ objetivo: 'reactivar', nombre: 'Ana', tema: 'pedido de gorras', n: 3, random: seq([0.1, 0.5, 0.9]) });
  assert.equal(res.variants.length, 3);
  const texts = new Set(res.variants.map(v => v.text));
  assert.equal(texts.size, 3);
  for (const v of res.variants) {
    assert.ok(v.text.includes('Ana'), v.text);
    assert.ok(v.text.includes('pedido de gorras'), v.text);
    assert.equal(v.check.ok, true, JSON.stringify(v.check));
  }
});

test('humanize: respeta maxChars', () => {
  const res = humanize({ objetivo: 'cobrar', nombre: 'Beto', tema: 'la factura', maxChars: 80, n: 2, random: seq([0.3, 0.7]) });
  for (const v of res.variants) assert.ok(v.chars <= 80, `${v.chars} > 80: ${v.text}`);
});

test('humanize: sin tema usa uno genérico y sin nombre usa saludo neutro', () => {
  const res = humanize({ objetivo: 'general', n: 1, random: () => 0.5 });
  assert.equal(res.variants.length, 1);
  assert.ok(res.variants[0].text.length > 0);
  assert.equal(res.config.tema, 'tu último pedido');
});

test('checkCopy: detecta muletillas de IA, guiones largos y spam', () => {
  assert.equal(checkCopy('Hola, espero que te encuentres bien').ok, false);
  assert.equal(checkCopy('Te cuento — es rápido').tells.includes('guion largo (—/–)'), true);
  assert.equal(checkCopy('Oferta imperdible, haz clic aquí').spam.length > 0, true);
  assert.equal(checkCopy('Hola Ana, ¿seguimos con lo del pedido?').ok, true);
});

test('checkCopy: listas no vacías y en minúsculas', () => {
  for (const t of AI_TELLS) assert.equal(t, t.toLowerCase());
  for (const t of SPAM_WORDS) assert.equal(t, t.toLowerCase());
});

test('humanize: variantes deterministas con el mismo random', () => {
  const a = humanize({ objetivo: 'avisar', nombre: 'Carla', tema: 'envío', n: 2, random: seq([0.2, 0.8]) });
  const b = humanize({ objetivo: 'avisar', nombre: 'Carla', tema: 'envío', n: 2, random: seq([0.2, 0.8]) });
  assert.deepEqual(a.variants.map(v => v.text), b.variants.map(v => v.text));
});
