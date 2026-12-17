#!/usr/bin/env node
// campaign.js - planificador de campañas de reactivación de WhatsApp.
// Regla de oro: SOLO se escribe a clientes que ya escribieron antes. Nada de números nuevos.
// Módulo puro y testeable (planCampaign) + estado en JSON + CLI mínimo.
// No envía nada: solo produce la cola y el copy. El envío real lo hace whatsapp-mcp.
const fs = require('node:fs');
const path = require('node:path');
const { normalizeTo, clampInt, resolveMedia } = require('./lib');

const DAY_MS = 24 * 60 * 60 * 1000;

const DEFAULT_TEMPLATE =
  'Hola {nombre}, ¿cómo estás? Te escribo por {tema}. Han pasado {dias} días desde tu último mensaje; ¿quieres que lo retomemos?';

const DEFAULTS = {
  template: DEFAULT_TEMPLATE,
  variants: [],                  // plantillas alternativas (variación anti-bot); si hay, se elige una al azar
  cooldownDays: 30,              // días mínimos entre campañas al mismo contacto
  maxPerDay: 20,                 // máximo de mensajes de campaña por día (incluye los ya enviados hoy)
  quietHours: { enabled: true, start: 20, end: 8 },
  minGapSeconds: 40,             // pausa mínima entre envíos
  maxGapSeconds: 180,            // pausa máxima entre envíos
  dailyWindowStart: '09:00',     // hora a la que puede empezar la ventana diaria
  mediaDir: '',                 // carpeta de fotos por cliente (opcional)
  requirePhoto: false           // si true, solo se incluyen clientes con foto
};

function emptyState() {
  return { lastCampaignAt: null, contacts: {}, optOut: [] };
}

// --- Utilidades de fecha, hora y contacto ---

function toDate(value) {
  if (value instanceof Date) return Number.isNaN(value.getTime()) ? null : value;
  if (typeof value === 'number' && Number.isFinite(value)) {
    return new Date(value < 1e12 ? value * 1000 : value); // segundos o milisegundos
  }
  if (typeof value === 'string' && value.trim()) {
    const t = Date.parse(value);
    return Number.isNaN(t) ? null : new Date(t);
  }
  return null;
}

// Hora como "HH:MM", "9" o 9 -> minutos desde medianoche.
function toMinutes(value, def) {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return Math.min(24 * 60 - 1, Math.max(0, Math.trunc(value) * 60));
  }
  if (typeof value === 'string') {
    const m = value.trim().match(/^(\d{1,2})(?::(\d{2}))?$/);
    if (m) {
      const h = Math.min(23, Math.max(0, Number(m[1])));
      const min = m[2] ? Math.min(59, Math.max(0, Number(m[2]))) : 0;
      return h * 60 + min;
    }
  }
  return def;
}

function contactKey(value) {
  if (value === undefined || value === null) return '';
  return normalizeTo(String(value));
}

// Mismo cliente aunque el número venga escrito distinto ("+57 300..." vs "57300...").
function sameContact(a, b) {
  const ka = contactKey(a).toLowerCase();
  const kb = contactKey(b).toLowerCase();
  if (!ka || !kb) return false;
  if (ka === kb) return true;
  const da = ka.replace(/\D/g, '');
  const db = kb.replace(/\D/g, '');
  return da.length >= 6 && db.length >= 6 && da === db;
}

function localDayKey(d) {
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
}

function num(value, def) {
  const n = Number(value);
  return Number.isFinite(n) ? n : def;
}

// --- Ventana permitida (horario laboral + horas de silencio) ---

function isQuiet(date, quiet) {
  if (!quiet.enabled) return false;
  const m = date.getHours() * 60 + date.getMinutes();
  return quiet.start <= quiet.end
    ? m >= quiet.start && m < quiet.end
    : m >= quiet.start || m < quiet.end;
}

function isAllowed(date, windowStartMin, quiet) {
  const m = date.getHours() * 60 + date.getMinutes();
  return m >= windowStartMin && !isQuiet(date, quiet);
}

// Primer instante permitido >= date (minuto a minuto; a lo sumo 3 días de búsqueda).
function nextAllowed(date, windowStartMin, quiet) {
  if (isAllowed(date, windowStartMin, quiet)) return new Date(date);
  const d = new Date(date);
  d.setSeconds(0, 0);
  d.setMinutes(d.getMinutes() + 1);
  const limit = 3 * 24 * 60;
  for (let i = 0; i < limit && !isAllowed(d, windowStartMin, quiet); i++) {
    d.setMinutes(d.getMinutes() + 1);
  }
  return d;
}

// --- Copy ---

function pickTemplate(options, rnd) {
  const variants = Array.isArray(options.variants)
    ? options.variants.filter((v) => typeof v === 'string' && v.trim())
    : [];
  if (!variants.length) return String(options.template || DEFAULT_TEMPLATE);
  return variants[Math.floor(rnd() * variants.length) % variants.length];
}

function fillTemplate(template, vars) {
  return String(template)
    .replace(/\{nombre\}/g, vars.nombre)
    .replace(/\{tema\}/g, vars.tema)
    .replace(/\{dias\}/g, String(vars.dias))
    .replace(/[ \t]+/g, ' ')
    .trim();
}

// --- Estado persistido ---

function normalizeState(raw) {
  const s = raw && typeof raw === 'object' && !Array.isArray(raw) ? raw : {};
  return {
    lastCampaignAt: s.lastCampaignAt || null,
    contacts: s.contacts && typeof s.contacts === 'object' && !Array.isArray(s.contacts) ? s.contacts : {},
    optOut: Array.isArray(s.optOut) ? s.optOut.slice() : []
  };
}

// Lee JSON tolerando el BOM que agregan algunos editores de Windows (Notepad, PowerShell).
function readJson(file) {
  const text = fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
  return JSON.parse(text);
}

function loadState(file) {
  if (!file) return emptyState();
  try {
    return normalizeState(readJson(file));
  } catch {
    return emptyState();
  }
}

function saveState(file, state) {
  if (!file) throw new Error('saveState: falta la ruta del archivo de estado.');
  const resolved = path.resolve(file);
  const dir = path.dirname(resolved);
  if (!fs.existsSync(dir)) {
    // Solo creamos directorios dentro del repo o del directorio de trabajo.
    const roots = [__dirname, process.cwd()].map((r) => path.resolve(r) + path.sep);
    if (!roots.some((root) => resolved.startsWith(root))) {
      throw new Error(`saveState: el directorio ${dir} no existe y está fuera del repo; créalo a mano.`);
    }
    fs.mkdirSync(dir, { recursive: true });
  }
  fs.writeFileSync(resolved, JSON.stringify(normalizeState(state), null, 2) + '\n');
  return resolved;
}

// --- Planificador ---

/**
 * Planifica una campaña de reactivación (no envía nada).
 * @param {object} input
 * @param {Array} input.clients [{ name, contact, lastInboundAt, lastTopic, optedOut? }]
 * @param {object} [input.options] template, variants, cooldownDays, maxPerDay, quietHours,
 *                                 minGapSeconds, maxGapSeconds, dailyWindowStart
 * @param {object} [input.state] { lastCampaignAt, contacts: { contacto: { lastAt } }, optOut: [] }
 * @param {Date|string|number} [input.now]
 * @param {Function} [input.random] inyectable (default Math.random) para pruebas reproducibles
 * @returns {{ queue: Array, rejected: Array, stats: object }}
 */
function planCampaign(input = {}) {
  const clients = Array.isArray(input.clients) ? input.clients : [];
  const raw = input.options && typeof input.options === 'object' ? input.options : {};
  const quiet = { ...DEFAULTS.quietHours, ...(raw.quietHours || {}) };
  quiet.enabled = quiet.enabled !== false;
  quiet.start = toMinutes(quiet.start, 20 * 60);
  quiet.end = toMinutes(quiet.end, 8 * 60);

  const options = { ...DEFAULTS, ...raw, quietHours: quiet };
  const cooldownDays = Math.max(0, num(options.cooldownDays, DEFAULTS.cooldownDays));
  const maxPerDay = clampInt(options.maxPerDay, { min: 0, max: 10000, def: DEFAULTS.maxPerDay });
  const minGap = Math.max(0, num(options.minGapSeconds, DEFAULTS.minGapSeconds));
  const maxGap = Math.max(minGap, num(options.maxGapSeconds, DEFAULTS.maxGapSeconds));
  const windowStart = toMinutes(options.dailyWindowStart, 9 * 60);
  const mediaDir = options.mediaDir || '';
  const requirePhoto = !!options.requirePhoto;

  const now = toDate(input.now) || new Date();
  const state = normalizeState(input.state);

  const rnd = typeof input.random === 'function' ? input.random : Math.random;
  const nextRandom = () => {
    const v = Number(rnd());
    return Number.isFinite(v) ? Math.min(0.999999, Math.max(0, v)) : 0.5;
  };

  // Cuántos mensajes de campaña ya salieron hoy (según el estado).
  const today = localDayKey(now);
  let sentToday = 0;
  for (const rec of Object.values(state.contacts)) {
    const d = toDate(rec && rec.lastAt);
    if (d && localDayKey(d) === today) sentToday++;
  }
  const remainingToday = Math.max(0, maxPerDay - sentToday);

  const findStateContact = (contact) => {
    for (const [key, rec] of Object.entries(state.contacts)) {
      if (sameContact(key, contact)) return rec || {};
    }
    return null;
  };

  const queue = [];
  const rejected = [];
  const seen = [];
  let cursor = new Date(now);

  for (const client of clients) {
    const contact = contactKey(client && client.contact);
    const name = String((client && client.name) || contact || '').trim() || contact;
    const reject = (reason) => rejected.push({ contact, reason });

    if (!contact) { reject('sin contacto'); continue; }
    if (seen.some((c) => sameContact(c, contact))) { reject('duplicado en la campaña'); continue; }
    seen.push(contact);

    const inbound = toDate(client && client.lastInboundAt);
    if (!inbound) { reject('sin historial entrante (sería spam)'); continue; }

    const optedOut = !!(client && client.optedOut) || state.optOut.some((c) => sameContact(c, contact));
    if (optedOut) { reject('opt-out'); continue; }

    const rec = findStateContact(contact);
    const lastSent = rec && toDate(rec.lastAt);
    if (lastSent && now.getTime() - lastSent.getTime() < cooldownDays * DAY_MS) {
      reject('cooldown');
      continue;
    }

    if (queue.length >= remainingToday) { reject('límite diario'); continue; }

    const template = pickTemplate(options, nextRandom);
    const dias = Math.max(0, Math.floor((now.getTime() - inbound.getTime()) / DAY_MS));
    const tema = String((client && client.lastTopic) || '').trim() || 'tu última consulta';
    const text = fillTemplate(template, { nombre: name, tema, dias });

    cursor = nextAllowed(cursor, windowStart, quiet);
    let photo = null;
    if (mediaDir) {
      const m = resolveMedia(mediaDir, { contact, name });
      if (m.ok) { photo = m.path; }
      else if (requirePhoto) { reject('sin foto'); continue; }
    }
    queue.push({ contact, name, text, photo, scheduledAt: cursor.toISOString() });

    const gapSeconds = minGap + nextRandom() * (maxGap - minGap);
    cursor = new Date(cursor.getTime() + Math.round(gapSeconds * 1000));
  }

  const porMotivo = {};
  for (const r of rejected) porMotivo[r.reason] = (porMotivo[r.reason] || 0) + 1;

  return {
    queue,
    rejected,
    stats: {
      total: clients.length,
      elegibles: queue.length,
      rechazados: rejected.length,
      porMotivo
    }
  };
}

// --- CLI ---

function usage() {
  return [
    'Uso:',
    '  node campaign.js plan --clients clientes.json [opciones]',
    '',
    'Opciones:',
    '  --template "Hola {nombre}, ..."   Plantilla (placeholders: {nombre}, {tema}, {dias})',
    '  --out cola.json                  Guarda la cola generada en JSON',
    '  --cooldown-days 30               Días mínimos entre campañas al mismo contacto',
    '  --max-per-day 20                 Máximo de mensajes de campaña por día',
    '  --quiet-start 20 --quiet-end 8   Horas de silencio (por defecto 20 -> 8)',
    '  --quiet-off                      Desactiva el horario de silencio',
    '  --window-start 09:00             Inicio de la ventana diaria',
    '  --min-gap 40 --max-gap 180       Segundos entre mensajes (ritmo humano)',
    '  --state estado.json              Estado previo (cooldown, opt-out, últimos envíos)',
    '  --save-state                     Guarda el estado tras planificar (requiere --state)',
    '  --now 2026-01-15T09:00:00         Fecha de referencia (pruebas/reproducción)',
    '  --seed 42                        Semilla para un ritmo reproducible',
    '',
    'Ejemplo:',
    '  node campaign.js plan --clients clientes.json --template "Hola {nombre}, te escribo por {tema}. Han pasado {dias} días." --out cola.json'
  ].join('\n');
}

function parseCli(argv) {
  const cmd = argv[0] || 'help';
  const flags = {};
  for (let i = 1; i < argv.length; i++) {
    const arg = argv[i];
    if (!arg.startsWith('--')) throw new Error(`Argumento no reconocido: ${arg}`);
    const key = arg.slice(2);
    const next = argv[i + 1];
    if (next === undefined || next.startsWith('--')) {
      flags[key] = true;
    } else {
      flags[key] = next;
      i++;
    }
  }
  return { cmd, flags };
}

function mulberry32(seed) {
  let a = seed >>> 0;
  return function () {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function readClients(file) {
  const raw = readJson(file);
  const list = Array.isArray(raw) ? raw : Array.isArray(raw.clients) ? raw.clients : null;
  if (!list) throw new Error('clientes.json debe ser un array o { "clients": [...] }');
  return list;
}

function main(argv) {
  const { cmd, flags } = parseCli(argv);
  if (cmd === 'help' || cmd === '--help' || cmd === '-h') {
    console.log(usage());
    return 0;
  }
  if (cmd !== 'plan') {
    console.log(usage());
    return 1;
  }

  if (!flags.clients || flags.clients === true) throw new Error('Falta --clients clientes.json');
  const clients = readClients(String(flags.clients));

  const options = {};
  if (flags.template !== undefined) options.template = String(flags.template);
  if (flags['cooldown-days'] !== undefined) options.cooldownDays = num(flags['cooldown-days'], DEFAULTS.cooldownDays);
  if (flags['max-per-day'] !== undefined) options.maxPerDay = num(flags['max-per-day'], DEFAULTS.maxPerDay);
  if (flags['min-gap'] !== undefined) options.minGapSeconds = num(flags['min-gap'], DEFAULTS.minGapSeconds);
  if (flags['max-gap'] !== undefined) options.maxGapSeconds = num(flags['max-gap'], DEFAULTS.maxGapSeconds);
  if (flags['window-start'] !== undefined) options.dailyWindowStart = String(flags['window-start']);
  if (flags['quiet-start'] !== undefined || flags['quiet-end'] !== undefined || flags['quiet-off']) {
    options.quietHours = {
      enabled: !flags['quiet-off'],
      start: flags['quiet-start'] !== undefined ? String(flags['quiet-start']) : DEFAULTS.quietHours.start,
      end: flags['quiet-end'] !== undefined ? String(flags['quiet-end']) : DEFAULTS.quietHours.end
    };
  }

  const stateFile = flags.state && flags.state !== true ? String(flags.state) : null;
  if (flags['save-state'] && !stateFile) throw new Error('--save-state requiere --state estado.json');
  const state = stateFile ? loadState(stateFile) : undefined;

  const now = flags.now ? new Date(String(flags.now)) : new Date();
  if (Number.isNaN(now.getTime())) throw new Error(`--now inválido: ${flags.now}`);
  const random = flags.seed !== undefined ? mulberry32(Number(flags.seed) || 1) : Math.random;

  const plan = planCampaign({ clients, options, state, now, random });

  console.log(`Campaña: ${plan.stats.total} clientes -> ${plan.stats.elegibles} elegibles, ${plan.stats.rechazados} rechazados`);
  for (const [reason, count] of Object.entries(plan.stats.porMotivo)) {
    console.log(`  - ${reason}: ${count}`);
  }
  console.log('');

  if (plan.queue.length) {
    console.log('Cola (ritmo humano):');
    plan.queue.forEach((m, i) => {
      console.log(`${i + 1}. ${m.scheduledAt}  ${m.name} <${m.contact}>`);
      console.log(`   ${m.text}`);
    });
  } else {
    console.log('Cola vacía: no hay clientes elegibles.');
  }
  console.log('');
  console.log('JSON de la cola:');
  console.log(JSON.stringify(plan.queue, null, 2));

  if (flags.out && flags.out !== true) {
    const out = path.resolve(String(flags.out));
    fs.writeFileSync(out, JSON.stringify(plan.queue, null, 2) + '\n');
    console.log(`\nCola guardada en ${out}`);
  }

  if (stateFile && flags['save-state']) {
    const updated = { ...state, lastCampaignAt: now.toISOString(), contacts: { ...state.contacts }, optOut: [...state.optOut] };
    for (const m of plan.queue) updated.contacts[m.contact] = { lastAt: m.scheduledAt };
    const saved = saveState(stateFile, updated);
    console.log(`Estado actualizado en ${saved}`);
  }

  return 0;
}

if (require.main === module) {
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (e) {
    console.error('Error: ' + e.message);
    process.exitCode = 1;
  }
}

module.exports = { planCampaign, loadState, saveState, DEFAULTS, DEFAULT_TEMPLATE };
