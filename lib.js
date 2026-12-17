// lib.js - utilidades puras de whatsapp-mcp (sin UI, testeables)
const path = require('node:path');
const fs = require('node:fs');

// Normaliza un destinatario: recorta, colapsa espacios y compacta números.
function normalizeTo(to) {
  if (typeof to !== 'string') return '';
  let t = to.trim().replace(/\s+/g, ' ');
  if (/^\+?[\d\s]+$/.test(t)) t = t.replace(/\s+/g, '');
  return t;
}

// Entero acotado con valor por defecto.
function clampInt(value, { min = 1, max = 50, def = 12 } = {}) {
  const n = Number(value);
  if (!Number.isFinite(n)) return def;
  return Math.min(max, Math.max(min, Math.trunc(n)));
}

// Código de error estable a partir del texto de un fallo.
function errorCodeFor(text) {
  const t = String(text || '');
  if (/Ventana de WhatsApp no encontrada|No se pudo abrir la app/i.test(t)) return 'WA_APP_NOT_OPEN';
  if (/no parece ser/i.test(t)) return 'WA_CHAT_MISMATCH';
  if (/No se encontró el chat/i.test(t)) return 'WA_CHAT_NOT_FOUND';
  if (/No se encontró el buscador/i.test(t)) return 'WA_SEARCH_NOT_FOUND';
  if (/No se encontró la caja de mensaje/i.test(t)) return 'WA_COMPOSE_NOT_FOUND';
  if (/No existe el archivo|No es un archivo/i.test(t)) return 'WA_FILE_NOT_FOUND';
  if (/Timeout|timed out|han pasado demasiado/i.test(t)) return 'WA_TIMEOUT';
  if (/isn't connected|is not connected|no está conectado/i.test(t)) return 'WA_BROWSER_NOT_CONNECTED';
  if (/Falta el parámetro/i.test(t)) return 'WA_PARAM_MISSING';
  if (/espera|rate|demasiados/i.test(t)) return 'WA_RATE_LIMITED';
  return 'WA_ERROR';
}

// Añade el código estable al resultado de error.
function withCode(res) {
  if (!res || !res.isError) return res;
  const code = errorCodeFor(res.text);
  const text = String(res.text || '').startsWith('[' + code + ']') ? res.text : `[${code}] ${res.text}`;
  return { ...res, code, text };
}

// Valida la ruta de un archivo a enviar.
function validFilePath(p, { maxBytes = 100 * 1024 * 1024 } = {}) {
  if (typeof p !== 'string' || !p.trim()) return { ok: false, error: 'Falta la ruta del archivo.' };
  if (!path.isAbsolute(p)) return { ok: false, error: `La ruta debe ser absoluta: ${p}` };
  let st;
  try { st = fs.statSync(p); } catch { return { ok: false, error: `No existe el archivo: ${p}` }; }
  if (!st.isFile()) return { ok: false, error: `No es un archivo: ${p}` };
  if (st.size > maxBytes) return { ok: false, error: `El archivo pesa ${(st.size / 1048576).toFixed(1)} MB y el máximo es ${maxBytes / 1048576} MB.` };
  return { ok: true, size: st.size };
}

// Limpia una fila de la lista de chats: "1 unread message X 4:15 PM último" -> "X".
function cleanChatLine(line) {
  let n = String(line || '').trim();
  n = n.replace(/^(Ver estado|View status)\s+/i, '');
  n = n.replace(/^\d+\s+(mensajes? no leídos?|mensajes? sin leer|unread messages?)\s+/i, '');
  n = n.replace(/\s+\d{1,2}:\d{2}\s*([ap]\.?\s?m\.?)?$/i, '');
  return n.trim();
}

// Recorta texto largo para logs/auditoría.
function truncate(text, max = 500) {
  const s = String(text || '');
  return s.length > max ? s.slice(0, max) + '…' : s;
}

// Fecha local YYYY-MM-DD para nombres de archivo.
function todayStamp(now = new Date()) {
  const p = (n) => String(n).padStart(2, '0');
  return `${now.getFullYear()}${p(now.getMonth() + 1)}${p(now.getDate())}`;
}

// Busca la foto de un cliente dentro de la carpeta de medios (jpg/png/webp),
// por número de contacto (solo dígitos) o por nombre normalizado.
function resolveMedia(mediaDir, { contact = '', name = '' } = {}) {
  if (!mediaDir || !fs.existsSync(mediaDir)) return { ok: false, error: `La carpeta de medios no existe: ${mediaDir}` };
  const exts = new Set(['.jpg', '.jpeg', '.png', '.webp']);
  let files = [];
  try { files = fs.readdirSync(mediaDir).filter(f => exts.has(path.extname(f).toLowerCase())); } catch { return { ok: false, error: `No se pudo leer ${mediaDir}` }; }
  if (!files.length) return { ok: false, error: `No hay fotos (jpg/png/webp) en ${mediaDir}` };
  const norm = (s) => String(s || '').toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^a-z0-9]/g, '');
  const digits = String(contact || '').replace(/\D/g, '');
  const wantName = norm(name);
  for (const f of files) {
    const base = norm(path.basename(f, path.extname(f)));
    if (digits.length >= 6 && base.includes(digits)) return { ok: true, path: path.join(mediaDir, f), file: f };
  }
  for (const f of files) {
    const base = norm(path.basename(f, path.extname(f)));
    if (wantName && (base === wantName || base.includes(wantName) || wantName.includes(base))) return { ok: true, path: path.join(mediaDir, f), file: f };
  }
  return { ok: false, error: `No se encontró foto para "${name || contact}" en ${mediaDir}` };
}

// Lista blanca: coincidencia exacta sobre la clave normalizada. Permite "*" (todo)
// y prefijos explícitos como "57300*". Vacía = sin restricción.
function allowlistMatch(allowlist, key) {
  if (!Array.isArray(allowlist) || allowlist.length === 0) return true;
  const k = String(key || '').toLowerCase();
  return allowlist.some(x => {
    const nx = normalizeTo(String(x)).toLowerCase();
    if (nx === '*') return true;
    if (nx.endsWith('*')) return k.startsWith(nx.slice(0, -1));
    return nx === k;
  });
}

module.exports = { normalizeTo, clampInt, errorCodeFor, withCode, validFilePath, cleanChatLine, truncate, todayStamp, resolveMedia, allowlistMatch };
