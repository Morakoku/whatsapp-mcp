// wa-toolkit.js
// Toolkit para WhatsApp Web: lectura backend + lectura DOM.
// Uso: inyectar en la pestaña de WhatsApp Web con browse eval; luego usar window.__WA.*
// Nota: el contenido de los mensajes está cifrado en IndexedDB (msgRowOpaqueData);
// por eso la lectura de texto se hace del DOM renderizado del chat abierto.
(() => {
  const openDb = (name) => new Promise((res, rej) => {
    const rq = indexedDB.open(name);
    rq.onsuccess = () => res(rq.result);
    rq.onerror = () => rej(rq.error);
    rq.onblocked = () => rej(new Error('IndexedDB bloqueada por otra pestaña/versión'));
  });
  const req = (rq) => new Promise((res, rej) => {
    rq.onsuccess = () => res(rq.result);
    rq.onerror = () => rej(rq.error);
  });
  const withStore = async (store, fn) => {
    const db = await openDb('model-storage');
    try {
      const tx = db.transaction(store, 'readonly');
      return await fn(tx.objectStore(store));
    } finally { db.close(); }
  };
  const deepAll = (sel) => {
    const res = [];
    const walk = (root) => {
      res.push(...root.querySelectorAll(sel));
      for (const el of root.querySelectorAll('*')) if (el.shadowRoot) walk(el.shadowRoot);
    };
    walk(document);
    return res;
  };
  const jidOf = (to) => (to && typeof to === 'object') ? (to._serialized || (to.user ? to.user + '@' + to.server : null)) : (to || null);
  const meta = (m) => ({ t: m.t, from: m.from, to: jidOf(m.to), type: m.type, ack: m.ack, media: m.mimetype || null });
  const clean = (s) => (s || '').replace(/\n+/g, ' ').trim();
  const csv = (rows, cols) => {
    const esc = (v) => { const s = v == null ? '' : String(v); return /[",\r\n]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s; };
    return [cols.join(',')].concat(rows.map(r => cols.map(c => esc(r[c])).join(','))).join('\r\n');
  };
  const directionOf = (el) => {
    const holder = el.closest('[data-id]') || el.parentElement;
    const dataId = (holder && holder.getAttribute && holder.getAttribute('data-id')) || '';
    const cls = String((holder && holder.className) || '');
    if (/^true_/.test(dataId) || /message-out/.test(cls)) return 'saliente';
    if (/^false_/.test(dataId) || /message-in/.test(cls)) return 'entrante';
    return 'desconocida';
  };

  const wa = {
    // --- IndexedDB (metadatos en claro) ---
    async chats(limit = 50) {
      const all = await withStore('chat', st => req(st.getAll()));
      return all.filter(c => (c.t || 0) > 0).sort((a, b) => (b.t || 0) - (a.t || 0)).slice(0, limit)
        .map(c => ({ id: c.id, name: c.name || c.formattedTitle || null, t: c.t, unread: c.unreadCount || 0 }));
    },
    async contacts(q = '', limit = 100) {
      const all = await withStore('contact', st => req(st.getAll()));
      const needle = q.toLowerCase();
      return all
        .filter(c => !needle || (((c.name || c.pushname || '') + ' ' + (c.id || '')).toLowerCase().includes(needle)))
        .slice(0, limit)
        .map(c => ({ id: c.id, name: c.name || c.pushname || null, phone: c.phoneNumber || null }));
    },
    // Metadatos de mensajes por chat (sin texto: el cuerpo está cifrado en IndexedDB)
    async messagesMeta(chatId, limit = 30) {
      const all = await withStore('message', st => req(st.getAll()));
      const f = all.filter(m => (m.internalId && m.internalId.startsWith(chatId)) || m.from === chatId || jidOf(m.to) === chatId)
        .sort((a, b) => (a.t || 0) - (b.t || 0));
      return f.slice(-limit).map(meta);
    },

    // --- DOM del chat abierto ---
    // Mensajes renderizados: [{fecha, autor, texto}]
    domMessages(limit = 30) {
      const els = deepAll('#main .copyable-text, main .copyable-text');
      const out = [];
      for (const e of els) {
        const pre = e.getAttribute('data-pre-plain-text') || '';
        const m = pre.match(/^\[(.*?)\] (.*?):\s*$/);
        out.push({ fecha: m ? m[1] : null, autor: m ? m[2] : null, texto: clean(e.innerText).slice(0, 800) });
      }
      return out.slice(-limit);
    },
    // Filas del chat abierto (incluye mensajes de sistema y archivos)
    domRows(limit = 30) {
      return deepAll('#main [role="row"]').map(e => clean(e.innerText).slice(0, 300)).filter(Boolean).slice(-limit);
    },
    // Mensajes del chat abierto con hora y dirección: [{hora, de, direccion, texto}]
    domMessagesDetailed(limit = 30) {
      const out = [];
      for (const e of deepAll('#main .copyable-text, main .copyable-text')) {
        const pre = e.getAttribute('data-pre-plain-text') || '';
        const m = pre.match(/^\[(.*?)\]\s*(.*?):\s*$/);
        const inside = m ? m[1] : '';
        const time = (inside.match(/\b\d{1,2}:\d{2}(?::\d{2})?\s*(?:[ap]\.?\s?m\.?)?/i) || [''])[0].trim();
        const direccion = directionOf(e);
        out.push({
          hora: time || null,
          de: direccion === 'saliente' ? 'yo' : (m ? m[2].trim() : null),
          direccion,
          texto: clean(e.innerText).slice(0, 800)
        });
      }
      return out.slice(-limit);
    },
    // Busca texto en el DOM del chat abierto y devuelve coincidencias con contexto.
    searchMessages(query, limit = 20) {
      const needle = String(query || '').toLowerCase();
      if (!needle) return [];
      const rows = deepAll('#main [role="row"]').map(e => clean(e.innerText)).filter(Boolean);
      const hits = [];
      rows.forEach((t, i) => {
        if (t.toLowerCase().includes(needle)) hits.push({ texto: t.slice(0, 400), antes: rows[i - 1] || null, despues: rows[i + 1] || null });
      });
      return hits.slice(0, limit);
    },
    // Contactos en CSV (id,name,phone) listo para guardar.
    async contactsCsv(limit = 500) {
      const all = await withStore('contact', st => req(st.getAll()));
      const rows = all.slice(0, limit).map(c => ({ id: c.id || '', name: c.name || c.pushname || '', phone: c.phoneNumber || '' }));
      return csv(rows, ['id', 'name', 'phone']);
    },
    // Chats en CSV (id,name,fecha,noLeidos).
    async chatsCsv(limit = 200) {
      const all = await withStore('chat', st => req(st.getAll()));
      const rows = all.filter(c => (c.t || 0) > 0).sort((a, b) => (b.t || 0) - (a.t || 0)).slice(0, limit)
        .map(c => ({ id: c.id, name: c.name || '', fecha: new Date((c.t || 0) * 1000).toISOString(), noLeidos: c.unreadCount || 0 }));
      return csv(rows, ['id', 'name', 'fecha', 'noLeidos']);
    },
    // Qué chat está abierto: "Escribir un mensaje para X"
    composeTarget() {
      const el = deepAll('footer [contenteditable="true"], footer [role="textbox"]')[0];
      return el ? el.getAttribute('aria-label') : null;
    },
    ts(t) { return t ? new Date(t * 1000).toISOString() : null; }
  };

  window.__WA = wa;
  return Object.keys(wa);
})()
