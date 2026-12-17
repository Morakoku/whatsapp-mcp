// Pruebas del planificador de campañas (sin envíos reales)
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { planCampaign, loadState, saveState } = require('../campaign');

const DAY = 24 * 60 * 60 * 1000;
const NOW = new Date(2026, 0, 15, 9, 0, 0); // 15 ene 2026, 09:00 hora local
const isoDaysAgo = (days) => new Date(NOW.getTime() - days * DAY).toISOString();

const baseOptions = {
  template: 'Hola {nombre}, te escribo por {tema}. Han pasado {dias} días.',
  cooldownDays: 30,
  maxPerDay: 20,
  quietHours: { enabled: true, start: 20, end: 8 },
  minGapSeconds: 40,
  maxGapSeconds: 180,
  dailyWindowStart: '09:00'
};

let seq = 0;
const client = (over = {}) => ({
  name: 'Ana',
  contact: `+57 300 111 22${String(33 + seq++).slice(-2)}`,
  lastInboundAt: isoDaysAgo(10),
  lastTopic: 'el pedido',
  ...over
});

test('rechaza números nuevos sin historial entrante (sería spam)', () => {
  const plan = planCampaign({
    clients: [client({ lastInboundAt: undefined })],
    options: baseOptions,
    now: NOW,
    random: () => 0.5
  });
  assert.equal(plan.queue.length, 0);
  assert.equal(plan.rejected.length, 1);
  assert.match(plan.rejected[0].reason, /sin historial entrante/);
  assert.deepEqual(plan.stats.total, 1);
  assert.equal(plan.stats.elegibles, 0);
  assert.equal(plan.stats.rechazados, 1);
});

test('rechaza opt-out del cliente y de la lista de estado', () => {
  const plan = planCampaign({
    clients: [
      client({ name: 'Opt', contact: '+57 300 000 1001', optedOut: true }),
      client({ name: 'State', contact: '+57 300 000 1002' })
    ],
    options: baseOptions,
    state: { optOut: ['+57 300 000 1002'] },
    now: NOW,
    random: () => 0.5
  });
  assert.equal(plan.queue.length, 0);
  assert.equal(plan.rejected.length, 2);
  for (const r of plan.rejected) assert.match(r.reason, /opt-out/);
});

test('cooldown por contacto: rechaza si el último envío es reciente y acepta si ya pasó', () => {
  const contact = '+57 300 000 2001';
  const options = baseOptions;
  const recent = planCampaign({
    clients: [client({ contact })],
    options,
    state: { contacts: { [contact]: { lastAt: new Date(NOW.getTime() - 5 * DAY).toISOString() } } },
    now: NOW,
    random: () => 0.5
  });
  assert.equal(recent.queue.length, 0);
  assert.match(recent.rejected[0].reason, /cooldown/);

  const old = planCampaign({
    clients: [client({ contact })],
    options,
    state: { contacts: { [contact]: { lastAt: new Date(NOW.getTime() - 40 * DAY).toISOString() } } },
    now: NOW,
    random: () => 0.5
  });
  assert.equal(old.queue.length, 1);
  assert.equal(old.rejected.length, 0);
});

test('límite diario: recorta la cola y cuenta lo ya enviado hoy', () => {
  const plan = planCampaign({
    clients: [
      client({ name: 'A', contact: '+57 300 000 3001' }),
      client({ name: 'B', contact: '+57 300 000 3002' }),
      client({ name: 'C', contact: '+57 300 000 3003' })
    ],
    options: { ...baseOptions, maxPerDay: 2 },
    now: NOW,
    random: () => 0.5
  });
  assert.equal(plan.queue.length, 2);
  assert.equal(plan.rejected.length, 1);
  assert.match(plan.rejected[0].reason, /límite diario/);

  // Si el estado ya registra un envío hoy, no queda cupo diario.
  const full = planCampaign({
    clients: [client({ contact: '+57 300 000 3004' })],
    options: { ...baseOptions, maxPerDay: 1 },
    state: { contacts: { '+57 300 000 3999': { lastAt: new Date(NOW.getTime() - 60 * 60 * 1000).toISOString() } } },
    now: NOW,
    random: () => 0.5
  });
  assert.equal(full.queue.length, 0);
  assert.match(full.rejected[0].reason, /límite diario/);
});

test('personaliza {nombre}, {tema} y {dias}', () => {
  const plan = planCampaign({
    clients: [client({ name: 'Ana', contact: '+57 300 000 4001', lastTopic: 'el pedido', lastInboundAt: isoDaysAgo(3) })],
    options: baseOptions,
    now: NOW,
    random: () => 0.5
  });
  assert.equal(plan.queue[0].text, 'Hola Ana, te escribo por el pedido. Han pasado 3 días.');
  assert.equal(plan.queue[0].name, 'Ana');

  // Sin lastTopic usa el fallback.
  const sinTema = planCampaign({
    clients: [client({ name: 'Beto', contact: '+57 300 000 4002', lastTopic: '', lastInboundAt: isoDaysAgo(1) })],
    options: baseOptions,
    now: NOW,
    random: () => 0.5
  });
  assert.match(sinTema.queue[0].text, /por tu última consulta/);
});

test('respeta la ventana: nunca programa dentro del horario de silencio', () => {
  const early = new Date(2026, 0, 15, 6, 30, 0); // antes de la ventana
  const plan = planCampaign({
    clients: [
      client({ name: 'A', contact: '+57 300 000 5001' }),
      client({ name: 'B', contact: '+57 300 000 5002' }),
      client({ name: 'C', contact: '+57 300 000 5003' })
    ],
    options: baseOptions,
    now: early,
    random: () => 0.5
  });
  assert.equal(plan.queue.length, 3);
  for (const m of plan.queue) {
    const d = new Date(m.scheduledAt);
    const h = d.getHours() + d.getMinutes() / 60;
    assert.ok(h >= 9 && h < 20, `fuera de la ventana 09:00-20:00: ${m.scheduledAt}`);
    assert.equal(d.getDate(), 15);
  }

  // De noche arranca al día siguiente a las 09:00.
  const night = new Date(2026, 0, 15, 22, 0, 0);
  const planNight = planCampaign({
    clients: [client({ contact: '+57 300 000 5004' })],
    options: baseOptions,
    now: night,
    random: () => 0.5
  });
  const first = new Date(planNight.queue[0].scheduledAt);
  assert.equal(first.getDate(), 16);
  assert.equal(first.getHours(), 9);
  assert.equal(first.getMinutes(), 0);
});

test('cola ordenada y espaciada con pausas dentro de min/max gap (random fijo)', () => {
  const clients = Array.from({ length: 5 }, (_, i) => client({ name: `C${i}`, contact: `+57 300 000 60${i}0` }));
  const plan = planCampaign({ clients, options: baseOptions, now: NOW, random: () => 0.5 });
  assert.equal(plan.queue.length, 5);

  const times = plan.queue.map((m) => Date.parse(m.scheduledAt));
  for (let i = 1; i < times.length; i++) {
    const gap = (times[i] - times[i - 1]) / 1000;
    assert.ok(times[i] > times[i - 1], 'scheduledAt debe ser creciente');
    assert.ok(gap >= 40 && gap <= 180, `gap ${gap}s fuera de [40,180]`);
  }
  // random 0.5 => 40 + 0.5 * (180 - 40) = 110 s exactos
  assert.equal((times[1] - times[0]) / 1000, 110);

  // Él random extremo también queda acotado.
  const seqRnd = [0, 0.999, 0.25];
  let i = 0;
  const plan2 = planCampaign({ clients: clients.slice(0, 4), options: baseOptions, now: NOW, random: () => seqRnd[i++ % seqRnd.length] });
  const t2 = plan2.queue.map((m) => Date.parse(m.scheduledAt));
  for (let j = 1; j < t2.length; j++) {
    const gap = (t2[j] - t2[j - 1]) / 1000;
    assert.ok(gap >= 40 && gap <= 180, `gap ${gap}s fuera de [40,180]`);
  }
});

test('un mismo cliente nunca recibe dos mensajes en la misma campaña', () => {
  const plan = planCampaign({
    clients: [
      client({ name: 'Ana', contact: '+57 300 111 2233' }),
      client({ name: 'Ana bis', contact: '+573001112233' })
    ],
    options: baseOptions,
    now: NOW,
    random: () => 0.5
  });
  assert.equal(plan.queue.length, 1);
  assert.equal(plan.rejected.length, 1);
  assert.match(plan.rejected[0].reason, /duplicado/);
});

test('variants: elige una plantilla distinta por cliente (anti-bot)', () => {
  const seqRnd = [0.1, 0.5, 0.9, 0.5];
  let i = 0;
  const plan = planCampaign({
    clients: [
      client({ name: 'Ana', contact: '+57 300 000 7001' }),
      client({ name: 'Beto', contact: '+57 300 000 7002' })
    ],
    options: { ...baseOptions, variants: ['A: {nombre}', 'B: {nombre}'] },
    now: NOW,
    random: () => seqRnd[i++ % seqRnd.length]
  });
  assert.equal(plan.queue[0].text, 'A: Ana');
  assert.equal(plan.queue[1].text, 'B: Beto');
});

test('loadState/saveState: ida y vuelta en JSON', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'campaign-'));
  const file = path.join(dir, 'state.json');
  try {
    assert.deepEqual(loadState(file), { lastCampaignAt: null, contacts: {}, optOut: [] });
    saveState(file, {
      lastCampaignAt: '2026-01-15T14:00:00.000Z',
      contacts: { '+57 300 111 2233': { lastAt: '2026-01-15T14:00:00.000Z' } },
      optOut: ['+57 300 999 8888']
    });
    const back = loadState(file);
    assert.equal(back.lastCampaignAt, '2026-01-15T14:00:00.000Z');
    assert.equal(back.contacts['+57 300 111 2233'].lastAt, '2026-01-15T14:00:00.000Z');
    assert.deepEqual(back.optOut, ['+57 300 999 8888']);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
