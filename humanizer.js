// humanizer.js - genera copy de WhatsApp con tono humano (anti-detector de bot)
// Reglas: frases cortas, una idea, sin muletillas de IA, sin palabras que disparan spam,
// personalización con el contexto del cliente y variantes para alternar entre mensajes.

const AI_TELLS = [
  'espero que te encuentres bien', 'espero que estés bien', 'no dudes en',
  'en el mundo de', 'potenciar', 'aprovecha esta oportunidad', 'estimado/a',
  'sin más por el momento', 'en este sentido', 'cabe destacar',
  'por medio de la presente', 'quedo atento a cualquier', 'como asistente'
];

const SPAM_WORDS = [
  'gratis', 'urgente!!!', 'haz clic aquí', 'click aquí', 'oferta imperdible',
  '100% gratis', 'gana dinero', 'premio', 'última oportunidad'
];

const GREETINGS = {
  es: ['Hola {nombre}', 'Buenas {nombre}', 'Hola {nombre}, ¿cómo estás?'],
  en: ['Hi {nombre}', 'Hey {nombre}']
};

const OPENERS = {
  reactivar: {
    es: ['quedó pendiente lo de {tema}', 'te escribo retomando lo de {tema}', 'volviendo a lo de {tema}'],
    en: ['we left {tema} pending', 'I am getting back to you about {tema}']
  },
  cobrar: {
    es: ['te escribo por la cuenta de cobro de {tema}', 'una cosa rápida sobre el pago de {tema}'],
    en: ['about the invoice for {tema}', 'a quick note about the payment for {tema}']
  },
  avisar: {
    es: ['una cosa rápida: {tema}', 'te cuento algo de {tema}', 'novedad con {tema}'],
    en: ['quick update on {tema}', 'news about {tema}']
  },
  agradecer: {
    es: ['gracias por {tema}', 'mil gracias por lo de {tema}'],
    en: ['thanks for {tema}', 'really appreciate {tema}']
  },
  general: {
    es: ['te escribo por {tema}', 'una pregunta sobre {tema}', 'hablamos de {tema}'],
    en: ['I am writing about {tema}', 'a question about {tema}']
  }
};

const CLOSERS = {
  es: ['¿Lo retomamos?', '¿Te parece si seguimos?', '¿Me cuentas?', '¿Qué dices?', '¿Seguimos con eso?'],
  en: ['Shall we pick it up?', 'Want to continue?', 'Let me know?', 'How does that sound?']
};

const DETAIL = {
  es: {
    cercano: ['sin afán', 'cuando puedas', 'es rapidito'],
    formal: ['cuando tenga un momento', 'quedo pendiente de su respuesta'],
    directo: []
  }
};

const DEFAULT_TEMA = { es: 'tu último pedido', en: 'your last order' };

function pick(arr, rnd) {
  if (!arr || arr.length === 0) return '';
  const i = Math.floor(rnd() * arr.length);
  return arr[Math.min(arr.length - 1, Math.max(0, i))];
}

function fill(tpl, vars) {
  return String(tpl || '').replace(/\{(\w+)\}/g, (m, k) => (vars[k] !== undefined && vars[k] !== '' ? String(vars[k]) : m));
}

// Revisa un texto ya escrito: muletillas de IA y palabras de spam.
function checkCopy(text) {
  const low = String(text || '').toLowerCase();
  const tells = AI_TELLS.filter(t => low.includes(t));
  const spam = SPAM_WORDS.filter(t => low.includes(t));
  const hasEmDash = /[—–]/.test(String(text || ''));
  if (hasEmDash) tells.push('guion largo (—/–)');
  return { ok: tells.length === 0 && spam.length === 0, tells, spam };
}

/**
 * Genera variantes de copy para WhatsApp.
 * @param {object} input { objetivo, nombre, tema, tono, idioma, maxChars, n, random }
 * @returns {{ variants: Array<{text, chars, check}>, config: object }}
 */
function humanize(input = {}) {
  const objetivo = OPENERS[input.objetivo] ? input.objetivo : 'general';
  const idioma = input.idioma === 'en' ? 'en' : 'es';
  const tono = ['cercano', 'formal', 'directo'].includes(input.tono) ? input.tono : 'cercano';
  const maxChars = Number.isFinite(Number(input.maxChars)) ? Math.max(60, Math.min(1000, Math.trunc(Number(input.maxChars)))) : 320;
  const n = Number.isFinite(Number(input.n)) ? Math.max(1, Math.min(10, Math.trunc(Number(input.n)))) : 3;
  const rnd = typeof input.random === 'function' ? input.random : Math.random;
  const nombre = String(input.nombre || '').trim();
  const tema = String(input.tema || '').trim() || DEFAULT_TEMA[idioma];
  const vars = { nombre: nombre || (idioma === 'es' ? 'vecino/a' : 'there'), tema };

  const variants = [];
  const seen = new Set();
  let guard = 0;
  while (variants.length < n && guard < n * 20) {
    guard++;
    const greet = fill(pick(GREETINGS[idioma], rnd), vars);
    const opener = fill(pick(OPENERS[objetivo][idioma], rnd), vars);
    const closer = pick(CLOSERS[idioma], rnd);
    const detalle = pick((DETAIL[idioma] || {})[tono] || [], rnd);

    let text = `${greet}, ${opener}.`;
    if (detalle) text += ` ${detalle.charAt(0).toUpperCase() + detalle.slice(1)}.`;
    if (maxChars - text.length >= closer.length + 2) text += ` ${closer}`;
    text = text.replace(/\s+/g, ' ').trim();
    if (text.length > maxChars) text = text.slice(0, maxChars - 1).trimEnd() + '…';

    const check = checkCopy(text);
    if (seen.has(text)) continue;
    if (!check.ok) continue; // descarta variantes con muletillas o spam
    seen.add(text);
    variants.push({ text, chars: text.length, check });
  }

  return {
    variants,
    config: { objetivo, idioma, tono, maxChars, n, nombre: nombre || null, tema }
  };
}

module.exports = { humanize, checkCopy, AI_TELLS, SPAM_WORDS };

// CLI de prueba: node humanizer.js reactivar "Ana" "pedido de gorras"
if (require.main === module) {
  const [objetivo = 'general', nombre = '', tema = ''] = process.argv.slice(2);
  const res = humanize({ objetivo, nombre, tema, n: 3 });
  for (const v of res.variants) console.log(`- (${v.chars}) ${v.text}`);
}
