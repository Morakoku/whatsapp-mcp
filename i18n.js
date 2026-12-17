// i18n.js - etiquetas de la interfaz de WhatsApp en español e inglés (puro, testeable)
const LANGS = ['es', 'en'];

// Diccionario por clave: cada clave tiene variantes ES y EN.
// La primera etiqueta suele ser el texto completo de la UI; las demás, variantes cortas.
const DICT = {
  search: {
    es: ['Buscar un chat o iniciar uno nuevo', 'Buscar'],
    en: ['Search or start a new chat', 'Search'],
  },
  attach: {
    es: ['Adjuntar', 'Adjuntar archivo'],
    en: ['Attach', 'Attach file'],
  },
  document: {
    es: ['Documento'],
    en: ['Document'],
  },
  photo: {
    es: ['Foto', 'Fotos'],
    en: ['Photo', 'Photos'],
  },
  send: {
    es: ['Enviar'],
    en: ['Send'],
  },
  addCaption: {
    es: ['Añade un comentario', 'Añadir comentario', 'Agregar comentario'],
    en: ['Add a caption', 'Add caption'],
  },
  messageBox: {
    es: ['Escribir un mensaje', 'Escribe un mensaje'],
    en: ['Type a message'],
  },
  chats: {
    es: ['Chats', 'Chat'],
    en: ['Chats', 'Chat'],
  },
  back: {
    es: ['Volver', 'Atrás'],
    en: ['Back'],
  },
  open: {
    es: ['Abrir'],
    en: ['Open'],
  },
  file_name: {
    es: ['Nombre del archivo'],
    en: ['File name'],
  },
  you: {
    es: ['Tú:', 'Tú'],
    en: ['You:', 'You'],
  },
};

// Palabras que delatan cada idioma. Se comparan como palabras completas
// (así "document" no cuenta como "documento" ni al revés).
const ES_MARKERS = [
  'mensaje', 'mensajes', 'chats', 'enviar', 'buscar', 'adjuntar',
  'archivo', 'archivos', 'documento', 'documentos', 'foto', 'fotos',
  'escribir', 'volver', 'atrás', 'abrir', 'nuevo', 'nueva', 'iniciar',
  'comentario', 'sin leer', 'no leídos',
];
const EN_MARKERS = [
  'message', 'messages', 'send', 'search', 'attach', 'file', 'files',
  'document', 'documents', 'photo', 'photos', 'type', 'back', 'open',
  'new', 'start', 'caption', 'unread', 'you',
];

// Normaliza "ES", "en-US", " es " => "es" | "en" | null.
function normalizeLang(lang) {
  if (typeof lang !== 'string') return null;
  const code = lang.trim().toLowerCase().split(/[-_]/)[0];
  return LANGS.includes(code) ? code : null;
}

// Etiquetas de una clave. Sin idioma devuelve las de ES y EN (útil para matchLabel).
function labels(key, lang) {
  const entry = DICT[key];
  if (!entry) {
    throw new Error(`i18n: clave desconocida "${key}". Claves disponibles: ${Object.keys(DICT).join(', ')}`);
  }
  if (lang === undefined || lang === null) return [...new Set([...entry.es, ...entry.en])];
  const code = normalizeLang(lang);
  if (!code) throw new Error(`i18n: idioma no soportado "${lang}". Usa "es" o "en".`);
  return entry[code].slice();
}

// ¿El texto de la UI contiene alguna etiqueta de la clave (en cualquier idioma)?
function matchLabel(text, key) {
  if (typeof text !== 'string') return false;
  const haystack = text.trim().toLowerCase();
  if (!haystack) return false;
  return labels(key).some((label) => haystack.includes(label.toLowerCase()));
}

function escapeRegExp(text) {
  return String(text).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// Coincide con el marcador como palabra completa (soporta acentos y frases).
function hasMarker(text, marker) {
  const re = new RegExp(`(^|[^\\p{L}\\p{N}])${escapeRegExp(marker)}($|[^\\p{L}\\p{N}])`, 'iu');
  return re.test(text);
}

function countMarkers(text, markers) {
  return markers.reduce((n, marker) => n + (hasMarker(text, marker) ? 1 : 0), 0);
}

// Idioma probable de un texto de la UI: 'es' | 'en' | null (sin señal o empate).
function detectLang(sampleText) {
  if (typeof sampleText !== 'string' || !sampleText.trim()) return null;
  const es = countMarkers(sampleText, ES_MARKERS);
  const en = countMarkers(sampleText, EN_MARKERS);
  if (!es && !en) return null;
  if (es === en) return null;
  return es > en ? 'es' : 'en';
}

// Prefijos del placeholder de la caja de mensaje. Sin idioma devuelve ambos.
function prefixesMessageBox(lang) {
  return labels('messageBox', lang);
}

// Volcado legible del diccionario, para depurar.
function toString() {
  return Object.entries(DICT)
    .map(([key, entry]) => `${key}: es=[${entry.es.join(' | ')}] en=[${entry.en.join(' | ')}]`)
    .join('\n');
}

module.exports = { labels, matchLabel, detectLang, prefixesMessageBox, toString };
