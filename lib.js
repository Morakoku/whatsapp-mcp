// lib.js - utilidades puras de whatsapp-mcp (sin UI, testeables)
const path = require('node:path');
const fs = require('node:fs');
const i18n = require('./i18n');

// Normaliza un destinatario: recorta, colapsa espacios y compacta números.
function normalizeTo(to) {
  if (typeof to !== 'string') return '';
  let t = to.trim().replace(/\s+/g, ' ');
  if (/^\+?[\d\s]+$/.test(t)) t = t.replace(/\s+/g, '');
  return t;
}

// ¿`name` es exactamente `target`? Nombre completo (sin acentos, mayúsculas ni signos) o
// el mismo teléfono con o sin código de país. "Ana" no es "Mariana" ni "Ana Ruiz".
// También se inyecta en la página de WhatsApp Web (y web.rs lleva una copia idéntica):
// no puede usar nada de fuera de la función.
function sameRecipient(name, target) {
  const words = (s) => String(s || '').normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
  const t = String(target || '').trim().replace(/^@+/, '');
  const a = words(name), b = words(t);
  if (!a || !b) return t !== '' && String(name || '').trim() === t;
  if (a === b) return true;
  const x = a.replace(/ /g, ''), y = b.replace(/ /g, '');
  const phone = /^[0-9]{8,}$/;
  return phone.test(x) && phone.test(y) && (x.endsWith(y) || y.endsWith(x));
}

// ¿`to` es alguien de la lista de "no contactar"? Más amplio que sameRecipient a propósito:
// ante la duda no se escribe. Misma semántica que assistant::same_contact (Rust).
function sameOptOut(listed, to) {
  const identity = (s) => {
    const n = normalizeTo(s);
    const digits = n.replace(/[^0-9]/g, '');
    return digits.length >= 6 ? digits : n.toLowerCase().normalize('NFD').replace(/[^a-z0-9]/g, '');
  };
  const a = identity(listed), b = identity(to);
  return sameRecipient(listed, to) || (a !== '' && a === b) || sameRecipient(a, b);
}

// Lista de "no contactar" (array o { contacts: [] }), compartida con el motor Rust. Sin
// archivo está vacía; si existe pero no se entiende lanza error: darla por vacía permitiría
// escribir a quien pidió que no.
function loadOptOut(file) {
  let text;
  try { text = fs.readFileSync(file, 'utf8'); } catch (e) {
    if (e.code === 'ENOENT') return [];
    throw new Error(`wa-optout.json ilegible: ${e.message}`);
  }
  let value;
  try { value = JSON.parse(text.replace(/^\uFEFF/, '')); } catch (e) { throw new Error(`wa-optout.json ilegible: ${e.message}`); }
  const list = value && !Array.isArray(value) ? value.contacts : value;
  if (!Array.isArray(list) || !list.every(x => typeof x === 'string')) throw new Error('wa-optout.json ilegible: debe ser una lista de textos');
  return list;
}

// Añade un contacto sin duplicar. Escribe en un temporal para no dejar la lista a medias.
function addOptOut(file, contact) {
  const c = normalizeTo(contact);
  const contacts = loadOptOut(file);
  const added = !contacts.some(x => sameOptOut(x, c));
  if (added) {
    contacts.push(c);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    const tmp = `${file}.${process.pid}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(contacts, null, 2));
    fs.renameSync(tmp, file);
  }
  return { added, contact: c, total: contacts.length, contacts };
}

// Quita un contacto de la lista de "no contactar". Devuelve cuántas entradas había.
function removeOptOut(file, contact) {
  const list = loadOptOut(file);
  const kept = list.filter(x => !sameOptOut(x, contact));
  if (kept.length < list.length) {
    const tmp = `${file}.${process.pid}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(kept, null, 2));
    fs.renameSync(tmp, file);
  }
  return list.length - kept.length;
}

// Formas conocidas de nombrar a un contacto: él mismo y el nombre y número de su ficha
// (audit/wa-clients.json, que mantiene el motor Rust). Dañado es un error, como la lista.
function contactAliases(file, to) {
  let cards = [];
  try { cards = JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '')); } catch (e) {
    if (e.code !== 'ENOENT') throw new Error(`wa-clients.json ilegible: ${e.message}`);
  }
  if (!Array.isArray(cards)) throw new Error('wa-clients.json ilegible: debe ser una lista');
  const out = [to];
  for (const c of cards) {
    const names = [c.name, c.number].filter(v => typeof v === 'string' && v);
    if (names.some(n => sameOptOut(n, to))) out.push(...names);
  }
  return [...new Set(out)];
}

// Carpetas desde las que se pueden enviar archivos: las de allowedRoots; sin ellas, las
// personales y media/; con "*", cualquiera (null). Igual que file_roots en config.rs.
function fileRoots(allowed, mediaDir, env = process.env) {
  if ((allowed || []).some(r => r.trim() === '*')) return null;
  if (allowed && allowed.length) return allowed;
  const names = ['Documents', 'Documentos', 'Desktop', 'Escritorio', 'Downloads', 'Descargas', 'Pictures', 'Imágenes', 'Videos', 'Vídeos', 'Music', 'Música'];
  const homes = [env.USERPROFILE, env.HOME, env.OneDrive].filter(Boolean);
  return [mediaDir, ...homes.flatMap(h => names.map(n => path.join(h, n)))];
}

// ¿El archivo está de verdad (resueltos los enlaces) dentro de alguna carpeta?
function insideRoots(file, roots) {
  const real = (p) => { try { return fs.realpathSync(p).toLowerCase(); } catch { return null; } };
  const abs = real(file);
  return !!abs && roots.map(real).some(r => r && (abs === r || abs.startsWith(r.endsWith(path.sep) ? r : r + path.sep)));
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
  if (/wa-config.*ilegible/i.test(t)) return 'WA_CONFIG_INVALID';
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

// --- Helpers de UI / idioma ---

function escapeRegExp(text) {
  return String(text).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// Fuente de regex con las etiquetas ES/EN de una clave de i18n: "Adjuntar|Attach".
// Sin idioma devuelve todas (útil cuando detectLang no tiene señal clara).
function labelPattern(key, lang) {
  return i18n.labels(key, lang).map(escapeRegExp).join('|');
}

// Tipo MIME aproximado por extensión (para adjuntos de WhatsApp Web).
const MIME_BY_EXT = {
  '.pdf': 'application/pdf', '.txt': 'text/plain', '.md': 'text/markdown', '.csv': 'text/csv',
  '.json': 'application/json', '.xml': 'application/xml', '.html': 'text/html',
  '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp', '.gif': 'image/gif',
  '.mp4': 'video/mp4', '.mp3': 'audio/mpeg', '.ogg': 'audio/ogg', '.wav': 'audio/wav',
  '.zip': 'application/zip', '.doc': 'application/msword',
  '.docx': 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  '.xls': 'application/vnd.ms-excel',
  '.xlsx': 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'
};
function mimeTypeFor(fileName) {
  return MIME_BY_EXT[path.extname(String(fileName || '')).toLowerCase()] || 'application/octet-stream';
}

// Parser tolerante de `browse tabs` (texto de tabla o JSON) -> [{id, url, title, busy}].
function parseBrowseTabs(text) {
  const raw = String(text == null ? '' : text).trim();
  if (!raw) return [];
  if (/^[[{]/.test(raw)) {
    try {
      const data = JSON.parse(raw);
      const list = Array.isArray(data) ? data : (Array.isArray(data.tabs) ? data.tabs : []);
      const out = [];
      for (const t of list) {
        if (!t || typeof t !== 'object') continue;
        const id = t.id != null ? t.id : (t.chosenId != null ? t.chosenId : (t.tabId != null ? t.tabId : t.tab));
        const url = t.url || t.tabUrl || '';
        if (id == null || !url) continue;
        out.push({
          id: String(id), url: String(url), title: String(t.title || ''),
          busy: t.busy === true || /^(busy|ocupado)$/i.test(String(t.state || ''))
        });
      }
      return out;
    } catch { }
  }
  const out = [];
  const seen = new Set();
  for (const line of raw.split(/\r?\n/)) {
    const l = line.trim();
    if (!l || /^[-=_|+ ]+$/.test(l)) continue;
    const m = l.match(/https?:\/\/[^\s"'<>|]+/);
    if (!m) continue;
    const url = m[0].replace(/[),.;]+$/, '');
    const idx = l.indexOf(m[0]);
    const before = l.slice(0, idx).trim().replace(/[:\-|]+$/, '').trim();
    const after = l.slice(idx + m[0].length).trim().replace(/^[:\-|]+/, '').trim();
    const beforeTok = (before.match(/([A-Za-z0-9._-]+)$/) || [])[1];
    const afterTok = (after.match(/^([A-Za-z0-9._-]+)/) || [])[1];
    const id = beforeTok || afterTok;
    if (!id) continue;
    const key = id + ' ' + url;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({
      id,
      url,
      title: (beforeTok ? after : before).replace(/\b(busy|ocupad[ao]|in use|en uso)\b/gi, '').replace(/\s+/g, ' ').trim(),
      busy: /\b(busy|ocupad[ao]|in use|en uso)\b/i.test(l)
    });
  }
  return out;
}

// Primera pestaña que apunta a WhatsApp Web; prefiere una que no esté ocupada.
function pickWaTab(tabs, host = 'web.whatsapp.com') {
  if (!Array.isArray(tabs)) return null;
  const needle = String(host || '').toLowerCase();
  const hits = tabs.filter(t => t && String(t.url || '').toLowerCase().includes(needle));
  return hits.find(t => !t.busy) || hits[0] || null;
}

// data-pre-plain-text de WhatsApp Web: "[4:04 p.m., 16/12/2026] Ana: " -> {hora, fecha, autor}
function parseMessageMeta(preText) {
  const s = String(preText || '');
  const m = s.match(/^\[(.*?)\]\s*(.*?):\s*$/s);
  const inside = m ? m[1] : '';
  const autor = m ? m[2].trim() : null;
  const timeMatch = inside.match(/\b\d{1,2}:\d{2}(?::\d{2})?\s*(?:[ap]\.?\s?m\.?)?/i);
  const hora = timeMatch ? timeMatch[0].trim() : null;
  let fecha = hora ? inside.replace(timeMatch[0], '') : inside;
  fecha = fecha.replace(/^[,\s]+|[,\s]+$/g, '') || null;
  return { hora, fecha, autor: autor || null };
}

// Dirección de una burbuja: data-id empieza por true_ (propio) / false_ (entrante),
// o clases message-out / message-in.
function messageDirection({ dataId = '', className = '' } = {}) {
  const id = String(dataId || '');
  const cls = String(className || '');
  if (/^true_/.test(id) || /\bmessage-out\b/.test(cls)) return 'saliente';
  if (/^false_/.test(id) || /\bmessage-in\b/.test(cls)) return 'entrante';
  return 'desconocida';
}

function formatMessagesText(messages) {
  if (!Array.isArray(messages)) return '';
  return messages.map((m) => {
    const hora = m && m.hora ? `[${m.hora}] ` : '';
    const de = m && m.de ? `${m.de}: ` : '';
    return `${hora}${de}${String((m && m.texto) || '').replace(/\s+/g, ' ').trim()}`.trimEnd();
  }).filter(l => l.trim()).join('\n');
}

function formatChatsText(chats) {
  if (!Array.isArray(chats)) return '';
  return chats.map((c) => {
    const name = String((c && (c.name || c.id)) || '?');
    const unread = c && c.noLeidos ? ` (${c.noLeidos} sin leer)` : '';
    const fecha = c && c.fecha ? ` · ${c.fecha}` : '';
    return `- ${name}${unread}${fecha}`;
  }).join('\n');
}

function formatSearchText(result) {
  if (!result || !Array.isArray(result.coincidencias)) return '';
  const total = result.total != null ? result.total : result.coincidencias.length;
  const head = `${total} coincidencia(s) para "${result.consulta || ''}":`;
  const lines = result.coincidencias.map((h, i) => {
    const t = String((h && h.texto) || '').replace(/\s+/g, ' ').trim();
    const antes = h && h.antes ? `   …${String(h.antes).replace(/\s+/g, ' ').trim()}` : '';
    const despues = h && h.despues ? `   ${String(h.despues).replace(/\s+/g, ' ').trim()}…` : '';
    return [`${i + 1}. ${t}`, antes, despues].filter(Boolean).join('\n');
  });
  return [head, ...lines].join('\n');
}

// Enmascara secuencias de 6+ dígitos (con separadores) conservando los últimos 4.
function maskDigits(text) {
  return String(text == null ? '' : text).replace(/\d(?:[\s().-]?\d){5,}/g, (m) => {
    const digits = m.replace(/\D/g, '');
    return '*'.repeat(Math.max(0, digits.length - 4)) + digits.slice(-4);
  });
}

// Copia de una entrada de auditoría con los campos sensibles enmascarados.
function privateAuditEntry(entry) {
  const out = { ...(entry || {}) };
  for (const k of ['to', 'from', 'contact', 'text', 'caption', 'output', 'path']) {
    if (typeof out[k] !== 'string' || !out[k]) continue;
    const masked = maskDigits(out[k]);
    // Un número se reconoce por sus últimos dígitos; nombres y textos no se guardan.
    const isNumber = ['to', 'from', 'contact'].includes(k) && masked !== out[k];
    out[k] = isNumber ? masked : `[oculto: ${[...out[k]].length} caracteres]`;
  }
  return out;
}

// ¿El entorno pide el modo --no-send (bloquear envíos reales)?
function noSendBlocked(env = process.env) {
  const v = String((env && env.WA_NO_SEND) || '').trim().toLowerCase();
  return v === '1' || v === 'true' || v === 'yes' || v === 'on';
}

// CSV mínimo (RFC 4180).
function csvEscape(value) {
  const s = value == null ? '' : String(value);
  return /[",\r\n]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s;
}
function toCsv(rows, columns) {
  const list = Array.isArray(rows) ? rows : [];
  const cols = Array.isArray(columns) && columns.length ? columns : Object.keys(list[0] || {});
  const lines = [cols.map(csvEscape).join(',')];
  for (const row of list) lines.push(cols.map(c => csvEscape(row ? row[c] : '')).join(','));
  return lines.join('\r\n');
}

// Marca de tiempo compacta para nombres de archivo: YYYYMMDD-HHMMSS.
function timeStamp(now = new Date()) {
  const p = (n) => String(n).padStart(2, '0');
  return `${now.getFullYear()}${p(now.getMonth() + 1)}${p(now.getDate())}-${p(now.getHours())}${p(now.getMinutes())}${p(now.getSeconds())}`;
}

// JSON.parse sin lanzar.
function safeJson(text, fallback = null) {
  try { return JSON.parse(String(text)); } catch { return fallback; }
}

module.exports = {
  normalizeTo, sameRecipient, sameOptOut, loadOptOut, addOptOut, removeOptOut, contactAliases, fileRoots, insideRoots, clampInt, errorCodeFor, withCode, validFilePath, cleanChatLine, truncate,
  resolveMedia, allowlistMatch,
  escapeRegExp, labelPattern, mimeTypeFor, parseBrowseTabs, pickWaTab, parseMessageMeta,
  messageDirection, formatMessagesText, formatChatsText, formatSearchText, maskDigits,
  privateAuditEntry, noSendBlocked, csvEscape, toCsv, timeStamp, safeJson
};
