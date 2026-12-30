/**
 * Рождественские и новогодние эффекты для osancara.com / olga.hara.center (совместимы со strict CSP).
 */
export const HOLIDAY_CSS_URL = '/scripts/holiday.css';
export const STORAGE_KEY = 'olga_holiday_effects';
export const MAX_BURST_PARTICLES = 90;

const SVG_NS = 'http://www.w3.org/2000/svg';
const BULB_CLASSES = [
  'holiday-bulb--gold',
  'holiday-bulb--champagne',
  'holiday-bulb--rose',
  'holiday-bulb--berry',
  'holiday-bulb--sage',
];
const BULB_COUNT = 18;

/** Определяет начальное состояние декора с учётом сохранённого выбора и prefers-reduced-motion. */
export function resolveInitialState(savedValue, prefersReducedMotion) {
  if (savedValue === 'on') {
    return { enabled: true, forced: true };
  }
  if (savedValue === 'off') {
    return { enabled: false, forced: false };
  }
  return { enabled: !prefersReducedMotion, forced: false };
}

/** Рассчитывает оптимальное число снежинок от площади окна браузера. */
export function computeFlakeCount(width, height) {
  const safeArea = Math.max(0, Number(width) || 0) * Math.max(0, Number(height) || 0);
  return Math.min(96, Math.max(30, Math.round(safeArea / 18000)));
}

/** Возвращает палитру снега, золотых искр и мягкого боке под светлую и тёмную тему. */
export function selectPalette(isDark) {
  if (isDark) {
    return {
      isDark: true,
      snowCore: [255, 250, 245],
      snowHalo: [237, 186, 219],
      snowMinAlpha: 0.34,
      snowMaxAlpha: 0.84,
      sparkleCore: [255, 224, 140],
      sparkleGlow: [255, 198, 92],
      bokehWarm: [255, 211, 142],
      bokehFrost: [237, 186, 219],
      burstCore: [255, 238, 178],
      burstGlow: [255, 211, 142],
    };
  }
  return {
    isDark: false,
    snowCore: [255, 255, 255],
    snowHalo: [148, 102, 132],
    snowMinAlpha: 0.42,
    snowMaxAlpha: 0.88,
    sparkleCore: [224, 166, 46],
    sparkleGlow: [188, 132, 30],
    bokehWarm: [232, 182, 74],
    bokehFrost: [194, 128, 162],
    burstCore: [228, 168, 42],
    burstGlow: [192, 132, 28],
  };
}

/** Вычисляет плавный порывистый ветер и параллакс от указателя мыши. */
export function computeWind(elapsed, pointerWind = 0) {
  const safeElapsed = Number.isFinite(elapsed) ? elapsed : 0;
  const safePointer = Number.isFinite(pointerWind) ? pointerWind : 0;
  return Math.sin(safeElapsed * 0.35) * 9 + Math.sin(safeElapsed * 0.82 + 1.4) * 4.5 + safePointer;
}

function rgba(rgb, alpha) {
  return `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, ${alpha.toFixed(3)})`;
}

/** Создаёт 3 слоя снежинок, золотое/розовое боке и мерцающие звёздочки. */
export function createParticles(width, height, count, rng = Math.random) {
  const safeW = Math.max(1, Number(width) || 1);
  const safeH = Math.max(1, Number(height) || 1);
  const safeCount = Math.max(0, Math.floor(Number(count) || 0));
  const particles = [];

  for (let i = 0; i < safeCount; i += 1) {
    let layer;
    let radius;
    let vy;
    let vx;
    let alphaWeight;

    if (i % 6 === 0) {
      layer = 'near';
      radius = 4.0 + rng() * 2.5;
      vy = 29 + rng() * 17;
      vx = (rng() - 0.5) * 14;
      alphaWeight = 0.85;
    } else if (i % 3 === 1) {
      layer = 'mid';
      radius = 2.0 + rng() * 1.5;
      vy = 21 + rng() * 14;
      vx = (rng() - 0.5) * 10;
      alphaWeight = 0.68;
    } else {
      layer = 'far';
      radius = 1.0 + rng() * 1.0;
      vy = 13 + rng() * 10;
      vx = (rng() - 0.5) * 7;
      alphaWeight = 0.45;
    }

    particles.push({
      kind: 'snow',
      layer,
      x: rng() * safeW,
      y: rng() * safeH,
      radius,
      vx,
      vy,
      swayAmp: 6 + rng() * 14,
      swayFreq: 0.4 + rng() * 0.7,
      phase: rng() * Math.PI * 2,
      rot: rng() * Math.PI * 2,
      vRot: (rng() - 0.5) * 0.9,
      alphaWeight,
    });
  }

  const sparkleCount = safeCount > 0 ? Math.max(6, Math.min(9, Math.round(safeCount / 10))) : 0;
  for (let j = 0; j < sparkleCount; j += 1) {
    particles.push({
      kind: 'sparkle',
      layer: 'glow',
      x: rng() * safeW,
      y: rng() * safeH * 0.75,
      radius: 3.4 + rng() * 2.8,
      vx: (rng() - 0.5) * 3,
      vy: -3 - rng() * 4,
      swayAmp: 4 + rng() * 6,
      swayFreq: 0.6 + rng() * 0.5,
      phase: rng() * Math.PI * 2,
      rot: 0,
      vRot: (rng() - 0.5) * 0.25,
      alphaWeight: 0.5 + rng() * 0.5,
    });
  }

  const bokehCount = safeCount > 0 ? Math.max(5, Math.min(8, Math.round(safeCount / 12))) : 0;
  for (let k = 0; k < bokehCount; k += 1) {
    particles.push({
      kind: 'bokeh',
      layer: 'bokeh',
      warm: k % 2 === 0,
      x: rng() * safeW,
      y: rng() * safeH,
      radius: 15 + rng() * 17,
      vx: (rng() - 0.5) * 8,
      vy: -5 - rng() * 7,
      swayAmp: 6 + rng() * 8,
      swayFreq: 0.25 + rng() * 0.35,
      phase: rng() * Math.PI * 2,
      rot: 0,
      vRot: 0,
      alphaWeight: 0.45 + rng() * 0.45,
    });
  }

  return particles;
}

/** Продвигает все фоновые частицы на шаг dt с переносом по краям экрана. */
export function stepParticles(particles, dt, elapsed, windOffset, width, height) {
  const safeDt = Math.min(0.05, Math.max(0, Number(dt) || 0));
  const safeW = Math.max(1, Number(width) || 1);
  const safeH = Math.max(1, Number(height) || 1);
  const safeElapsed = Number.isFinite(elapsed) ? elapsed : 0;
  const safeWind = Number.isFinite(windOffset) ? windOffset : 0;

  for (let i = 0; i < particles.length; i += 1) {
    const p = particles[i];
    const drift = Math.sin(safeElapsed * p.swayFreq + p.phase) * p.swayAmp;
    const windScale = p.kind === 'bokeh'
      ? 0.3
      : p.kind === 'sparkle'
        ? 0.25
        : p.layer === 'near'
          ? 1.15
          : p.layer === 'mid'
            ? 0.75
            : 0.4;

    p.x += (p.vx + drift + safeWind * windScale) * safeDt;
    p.y += p.vy * safeDt;
    p.rot += p.vRot * safeDt;

    const margin = p.radius + 10;
    if (p.y > safeH + margin) {
      p.y = -margin;
      p.x = ((p.x % safeW) + safeW) % safeW;
    } else if (p.y < -margin) {
      p.y = safeH + margin;
    }

    if (p.x > safeW + margin) {
      p.x = -margin;
    } else if (p.x < -margin) {
      p.x = safeW + margin;
    }
  }
}

/** Создаёт всплеск золотых 4-лучевых искр в точке клика. */
export function createBurst(x, y, count = 14, rng = Math.random) {
  const originX = Number.isFinite(x) ? x : 0;
  const originY = Number.isFinite(y) ? y : 0;
  const total = Math.max(0, Math.min(24, Math.floor(count)));
  const sparkles = [];
  for (let i = 0; i < total; i += 1) {
    const angle = (Math.PI * 2 * i) / Math.max(1, total) + (rng() - 0.5) * 0.45;
    const speed = 38 + rng() * 92;
    sparkles.push({
      star: i % 3 !== 2,
      x: originX,
      y: originY,
      vx: Math.cos(angle) * speed,
      vy: Math.sin(angle) * speed - 22,
      gravity: 55,
      drag: 0.97,
      radius: 2.2 + rng() * 3.4,
      rot: rng() * Math.PI,
      vRot: (rng() - 0.5) * 4.2,
      life: 0,
      maxLife: 0.55 + rng() * 0.5,
    });
  }
  return sparkles;
}

/** Обновляет искры клика, удаляя угасшие частицы. */
export function stepBursts(bursts, dt) {
  const safeDt = Math.min(0.05, Math.max(0, Number(dt) || 0));
  const alive = [];
  for (let i = 0; i < bursts.length; i += 1) {
    const p = bursts[i];
    const damp = Math.pow(p.drag, safeDt * 60);
    p.vx *= damp;
    p.vy = p.vy * damp + p.gravity * safeDt;
    p.x += p.vx * safeDt;
    p.y += p.vy * safeDt;
    p.rot += p.vRot * safeDt;
    p.life += safeDt;
    if (p.life < p.maxLife) {
      alive.push(p);
    }
  }
  return alive;
}

function drawCrystalFlake(ctx, x, y, radius, rot, alpha, palette) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(rot);
  ctx.strokeStyle = rgba(palette.snowHalo, alpha * (palette.isDark ? 0.65 : 0.78));
  ctx.lineWidth = palette.isDark ? 1.15 : 1.35;
  ctx.lineCap = 'round';

  for (let branch = 0; branch < 3; branch += 1) {
    ctx.beginPath();
    ctx.moveTo(-radius, 0);
    ctx.lineTo(radius, 0);
    ctx.stroke();

    const tick = radius * 0.38;
    const tickPos = radius * 0.56;
    ctx.beginPath();
    ctx.moveTo(tickPos - tick * 0.45, -tick * 0.6);
    ctx.lineTo(tickPos, 0);
    ctx.lineTo(tickPos - tick * 0.45, tick * 0.6);
    ctx.moveTo(-tickPos + tick * 0.45, -tick * 0.6);
    ctx.lineTo(-tickPos, 0);
    ctx.lineTo(-tickPos + tick * 0.45, tick * 0.6);
    ctx.stroke();

    ctx.rotate(Math.PI / 3);
  }

  ctx.fillStyle = rgba(palette.snowCore, Math.min(1, alpha + 0.15));
  ctx.beginPath();
  ctx.arc(0, 0, Math.max(1.1, radius * 0.2), 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawSparkle(ctx, p, elapsed, palette) {
  const pulse = 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(elapsed * 2.1 + p.phase));
  const alpha = (palette.isDark ? 0.82 : 0.68) * p.alphaWeight * pulse;
  const r = p.radius * (0.85 + 0.25 * pulse);

  ctx.save();
  ctx.translate(p.x, p.y);
  ctx.rotate(p.rot);

  const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, r * 1.9);
  glow.addColorStop(0, rgba(palette.sparkleCore, alpha));
  glow.addColorStop(0.55, rgba(palette.sparkleGlow, alpha * 0.35));
  glow.addColorStop(1, rgba(palette.sparkleGlow, 0));
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(0, 0, r * 1.9, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = rgba(palette.sparkleCore, Math.min(1, alpha * 1.15));
  ctx.beginPath();
  ctx.moveTo(0, -r);
  ctx.quadraticCurveTo(r * 0.16, -r * 0.16, r, 0);
  ctx.quadraticCurveTo(r * 0.16, r * 0.16, 0, r);
  ctx.quadraticCurveTo(-r * 0.16, r * 0.16, -r, 0);
  ctx.quadraticCurveTo(-r * 0.16, -r * 0.16, 0, -r);
  ctx.fill();
  ctx.restore();
}

function drawBokeh(ctx, p, elapsed, palette) {
  const pulse = 0.75 + 0.25 * Math.sin(elapsed * 1.1 + p.phase);
  const alpha = (palette.isDark ? 0.14 : 0.12) * p.alphaWeight * pulse;
  const color = p.warm ? palette.bokehWarm : palette.bokehFrost;
  const grad = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, p.radius);
  grad.addColorStop(0, rgba(color, alpha));
  grad.addColorStop(0.55, rgba(color, alpha * 0.42));
  grad.addColorStop(1, rgba(color, 0));

  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.arc(p.x, p.y, p.radius, 0, Math.PI * 2);
  ctx.fill();
}

function drawBurstSparkle(ctx, p, palette) {
  const progress = Math.min(1, Math.max(0, p.life / Math.max(0.01, p.maxLife)));
  const fade = (1 - progress) * (1 - progress);
  const r = p.radius * (1 - progress * 0.35);

  ctx.save();
  ctx.translate(p.x, p.y);
  ctx.rotate(p.rot);

  const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, r * 2.1);
  glow.addColorStop(0, rgba(palette.burstCore, 0.9 * fade));
  glow.addColorStop(0.5, rgba(palette.burstGlow, 0.38 * fade));
  glow.addColorStop(1, rgba(palette.burstGlow, 0));
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(0, 0, r * 2.1, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = rgba(palette.burstCore, Math.min(1, fade * 1.1));
  ctx.beginPath();
  if (p.star) {
    ctx.moveTo(0, -r * 1.25);
    ctx.quadraticCurveTo(r * 0.18, -r * 0.18, r * 1.25, 0);
    ctx.quadraticCurveTo(r * 0.18, r * 0.18, 0, r * 1.25);
    ctx.quadraticCurveTo(-r * 0.18, r * 0.18, -r * 1.25, 0);
    ctx.quadraticCurveTo(-r * 0.18, -r * 0.18, 0, -r * 1.25);
  } else {
    ctx.arc(0, 0, Math.max(1, r * 0.55), 0, Math.PI * 2);
  }
  ctx.fill();
  ctx.restore();
}

/** Отрисовывает кадр сцены: боке, 3 слоя снега, фоновые искры и всплески клика. */
export function drawScene(ctx, width, height, particles, elapsed, palette, bursts = []) {
  ctx.clearRect(0, 0, width, height);

  for (let i = 0; i < particles.length; i += 1) {
    const p = particles[i];
    if (p.kind === 'bokeh') {
      drawBokeh(ctx, p, elapsed, palette);
      continue;
    }
    if (p.kind === 'sparkle') {
      drawSparkle(ctx, p, elapsed, palette);
      continue;
    }

    const baseAlpha = palette.snowMinAlpha + (palette.snowMaxAlpha - palette.snowMinAlpha) * p.alphaWeight;
    if (p.layer === 'near') {
      drawCrystalFlake(ctx, p.x, p.y, p.radius, p.rot, baseAlpha, palette);
      continue;
    }

    const haloRadius = p.radius * (p.layer === 'mid' ? 1.8 : 1.5);
    const grad = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, haloRadius);
    grad.addColorStop(0, rgba(palette.snowCore, baseAlpha));
    grad.addColorStop(0.58, rgba(palette.snowHalo, baseAlpha * (palette.isDark ? 0.55 : 0.72)));
    grad.addColorStop(1, rgba(palette.snowHalo, 0));

    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(p.x, p.y, haloRadius, 0, Math.PI * 2);
    ctx.fill();
  }

  for (let j = 0; j < bursts.length; j += 1) {
    drawBurstSparkle(ctx, bursts[j], palette);
  }
}

/** Однократно подключает внешний CSS праздничных эффектов без изменения минифицированных бандлов. */
export function ensureStylesheet(doc, href = HOLIDAY_CSS_URL) {
  const head = doc.head || doc.documentElement;
  if (!head || doc.querySelector?.('[data-holiday-css="1"]')) {
    return null;
  }
  const link = doc.createElement('link');
  link.rel = 'stylesheet';
  link.href = href;
  link.setAttribute('data-holiday-css', '1');
  head.appendChild(link);
  return link;
}

function createSvgElement(doc, tag, attrs) {
  const node = doc.createElementNS(SVG_NS, tag);
  for (const [key, val] of Object.entries(attrs)) {
    node.setAttribute(key, val);
  }
  return node;
}

function buildGarland(doc) {
  const wrapper = doc.createElement('div');
  wrapper.className = 'holiday-garland';
  wrapper.setAttribute('aria-hidden', 'true');

  const wire = createSvgElement(doc, 'svg', {
    class: 'holiday-wire',
    viewBox: '0 0 1200 18',
    preserveAspectRatio: 'none',
  });
  wire.appendChild(createSvgElement(doc, 'path', {
    d: 'M 0 2 Q 75 15 150 2 T 300 2 T 450 2 T 600 2 T 750 2 T 900 2 T 1050 2 T 1200 2',
  }));
  wrapper.appendChild(wire);

  const bulbs = doc.createElement('div');
  bulbs.className = 'holiday-bulbs';
  for (let i = 0; i < BULB_COUNT; i += 1) {
    const bulb = doc.createElement('span');
    bulb.className = `holiday-bulb ${BULB_CLASSES[i % BULB_CLASSES.length]}`;
    bulbs.appendChild(bulb);
  }
  wrapper.appendChild(bulbs);
  return wrapper;
}

function buildToggleButton(doc) {
  const btn = doc.createElement('button');
  btn.type = 'button';
  btn.className = 'holiday-toggle';
  btn.setAttribute('aria-label', 'Переключить рождественские и новогодние эффекты');

  const svg = createSvgElement(doc, 'svg', {
    class: 'holiday-toggle-icon',
    viewBox: '0 0 24 24',
    'aria-hidden': 'true',
  });
  const lines = [
    { x1: '12', y1: '2', x2: '12', y2: '22' },
    { x1: '3.3', y1: '7', x2: '20.7', y2: '17' },
    { x1: '20.7', y1: '7', x2: '3.3', y2: '17' },
    { x1: '9.5', y1: '4.5', x2: '12', y2: '7' },
    { x1: '14.5', y1: '4.5', x2: '12', y2: '7' },
    { x1: '9.5', y1: '19.5', x2: '12', y2: '17' },
    { x1: '14.5', y1: '19.5', x2: '12', y2: '17' },
  ];
  for (let i = 0; i < lines.length; i += 1) {
    svg.appendChild(createSvgElement(doc, 'line', lines[i]));
  }
  btn.appendChild(svg);

  const label = doc.createElement('span');
  label.className = 'holiday-toggle-text';
  btn.appendChild(label);
  return { btn, label };
}

function readStorage(win, key) {
  try {
    return win.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(win, key, value) {
  try {
    win.localStorage.setItem(key, value);
    return true;
  } catch {
    return false;
  }
}

/** Инициализирует рождественские и новогодние эффекты и возвращает контроллер управления. */
export function initHolidayEffects(doc = globalThis.document, win = globalThis.window, rng = Math.random) {
  const root = doc?.documentElement;
  if (!root || !doc.body || !win || doc.querySelector?.('.holiday-toggle')) {
    return null;
  }

  ensureStylesheet(doc, HOLIDAY_CSS_URL);

  const motionMq = typeof win.matchMedia === 'function'
    ? win.matchMedia('(prefers-reduced-motion: reduce)')
    : null;
  const darkMq = typeof win.matchMedia === 'function'
    ? win.matchMedia('(prefers-color-scheme: dark)')
    : null;

  let state = resolveInitialState(
    readStorage(win, STORAGE_KEY),
    Boolean(motionMq && motionMq.matches),
  );
  let palette = selectPalette(Boolean(darkMq && darkMq.matches));

  const aurora = doc.createElement('div');
  aurora.className = 'holiday-aurora';
  aurora.setAttribute('aria-hidden', 'true');
  doc.body.appendChild(aurora);

  const header = doc.querySelector('.site-header');
  const garland = buildGarland(doc);
  if (header) {
    header.appendChild(garland);
  } else {
    garland.classList.add('holiday-garland--fixed');
    doc.body.appendChild(garland);
  }

  const canvas = doc.createElement('canvas');
  canvas.className = 'holiday-snow';
  canvas.setAttribute('aria-hidden', 'true');
  doc.body.appendChild(canvas);

  const toggleUi = buildToggleButton(doc);
  doc.body.appendChild(toggleUi.btn);

  const ctx = canvas.getContext('2d');
  let width = win.innerWidth || 1024;
  let height = win.innerHeight || 768;
  let particles = createParticles(width, height, computeFlakeCount(width, height), rng);
  let bursts = [];
  let rafId = 0;
  let lastTs = 0;
  let elapsed = 0;
  let pointerWindTarget = 0;
  let pointerWindCurrent = 0;

  function resizeCanvas() {
    width = Math.max(1, win.innerWidth || 1024);
    height = Math.max(1, win.innerHeight || 768);
    const dpr = Math.min(Math.max(win.devicePixelRatio || 1, 1), 2);
    canvas.width = Math.floor(width * dpr);
    canvas.height = Math.floor(height * dpr);
    if (ctx) {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
    const targetCount = computeFlakeCount(width, height);
    if (Math.abs(particles.length - targetCount) > 22) {
      particles = createParticles(width, height, targetCount, rng);
    }
  }

  function stopAnimation() {
    if (rafId && typeof win.cancelAnimationFrame === 'function') {
      win.cancelAnimationFrame(rafId);
    }
    rafId = 0;
    lastTs = 0;
  }

  function frame(ts) {
    rafId = 0;
    if (!state.enabled || doc.hidden || !ctx) {
      return;
    }
    const rawDt = lastTs ? (ts - lastTs) / 1000 : 0.016;
    const dt = Math.min(0.05, Math.max(0, rawDt));
    lastTs = ts;
    elapsed += dt;
    pointerWindCurrent += (pointerWindTarget - pointerWindCurrent) * 0.06;
    pointerWindTarget *= 0.96;

    const wind = computeWind(elapsed, pointerWindCurrent);
    stepParticles(particles, dt, elapsed, wind, width, height);
    bursts = stepBursts(bursts, dt);
    drawScene(ctx, width, height, particles, elapsed, palette, bursts);
    rafId = win.requestAnimationFrame(frame);
  }

  function syncState() {
    root.dataset.holiday = state.enabled ? 'on' : 'off';
    root.dataset.holidayForce = state.forced ? 'true' : 'false';
    canvas.hidden = !state.enabled;
    toggleUi.btn.setAttribute('aria-pressed', state.enabled ? 'true' : 'false');
    toggleUi.label.textContent = state.enabled ? 'Праздник: вкл' : 'Праздник: выкл';

    if (state.enabled && !doc.hidden && ctx && typeof win.requestAnimationFrame === 'function') {
      if (!rafId) {
        rafId = win.requestAnimationFrame(frame);
      }
    } else {
      stopAnimation();
      if (!state.enabled) {
        bursts = [];
      }
      if (ctx) {
        ctx.clearRect(0, 0, width, height);
      }
    }
  }

  function onToggleClick() {
    state.enabled = !state.enabled;
    state.forced = state.enabled;
    writeStorage(win, STORAGE_KEY, state.enabled ? 'on' : 'off');
    syncState();
  }

  function onResize() {
    resizeCanvas();
    if (state.enabled && ctx && !doc.hidden) {
      drawScene(ctx, width, height, particles, elapsed, palette, bursts);
    }
  }

  function onPointerMove(ev) {
    if (!state.enabled) return;
    const ratio = ev.clientX / Math.max(1, width) - 0.5;
    pointerWindTarget = ratio * 28;
  }

  function onPointerDown(ev) {
    if (!state.enabled) return;
    if (ev.target?.closest?.('.holiday-toggle')) return;
    bursts.push(...createBurst(ev.clientX, ev.clientY, 14, rng));
    if (bursts.length > MAX_BURST_PARTICLES) {
      bursts.splice(0, bursts.length - MAX_BURST_PARTICLES);
    }
  }

  function onVisibilityChange() {
    syncState();
  }

  function onDarkChange(ev) {
    palette = selectPalette(Boolean(ev.matches));
    if (state.enabled && ctx && !doc.hidden) {
      drawScene(ctx, width, height, particles, elapsed, palette, bursts);
    }
  }

  function onMotionChange(ev) {
    const stored = readStorage(win, STORAGE_KEY);
    if (stored !== 'on' && stored !== 'off') {
      state = resolveInitialState(null, Boolean(ev.matches));
      syncState();
    }
  }

  toggleUi.btn.addEventListener('click', onToggleClick);
  win.addEventListener('resize', onResize);
  win.addEventListener('pointermove', onPointerMove, { passive: true });
  win.addEventListener('pointerdown', onPointerDown, { passive: true });
  doc.addEventListener('visibilitychange', onVisibilityChange);

  if (darkMq && typeof darkMq.addEventListener === 'function') {
    darkMq.addEventListener('change', onDarkChange);
  }
  if (motionMq && typeof motionMq.addEventListener === 'function') {
    motionMq.addEventListener('change', onMotionChange);
  }

  resizeCanvas();
  syncState();

  return {
    isEnabled: () => state.enabled,
    destroy() {
      stopAnimation();
      toggleUi.btn.removeEventListener('click', onToggleClick);
      win.removeEventListener('resize', onResize);
      win.removeEventListener('pointermove', onPointerMove);
      win.removeEventListener('pointerdown', onPointerDown);
      doc.removeEventListener('visibilitychange', onVisibilityChange);
      if (darkMq && typeof darkMq.removeEventListener === 'function') {
        darkMq.removeEventListener('change', onDarkChange);
      }
      if (motionMq && typeof motionMq.removeEventListener === 'function') {
        motionMq.removeEventListener('change', onMotionChange);
      }
    },
  };
}

/** Выполняет автозапуск эффектов в браузерной среде после готовности DOM. */
export function autoInitHolidayEffects(doc = globalThis.document, win = globalThis.window) {
  if (!doc || !win) return null;
  if (doc.readyState === 'loading') {
    const onReady = () => initHolidayEffects(doc, win);
    doc.addEventListener('DOMContentLoaded', onReady, { once: true });
    return null;
  }
  return initHolidayEffects(doc, win);
}

autoInitHolidayEffects();
