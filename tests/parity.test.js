// Paridad JS: valida los fixtures dorados compartidos con el motor Rust (rust/tests/parity.rs)
const test = require('node:test');
const assert = require('node:assert');
const fx = require('./fixtures/parity.json');
const { normalizeTo, cleanChatLine, errorCodeFor } = require('../lib');
const i18n = require('../i18n');

test('paridad: normalizeTo', () => {
  for (const [input, expected] of fx.normalizeTo) assert.equal(normalizeTo(input), expected, input);
});

test('paridad: cleanChatLine', () => {
  for (const [input, expected] of fx.cleanChatLine) assert.equal(cleanChatLine(input), expected, input);
});

test('paridad: errorCodeFor', () => {
  for (const [input, expected] of fx.errorCodeFor) assert.equal(errorCodeFor(input), expected, input);
});

test('paridad: i18n labels', () => {
  for (const [key, langs] of Object.entries(fx.labels)) {
    for (const [lang, expected] of Object.entries(langs)) {
      assert.deepEqual(i18n.labels(key, lang), expected, `${key} ${lang}`);
    }
  }
});

test('paridad: detectLang', () => {
  for (const [input, expected] of fx.detectLang) assert.equal(i18n.detectLang(input), expected, input);
});
