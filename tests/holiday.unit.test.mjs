import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import {
  HOLIDAY_CSS_URL,
  MAX_BURST_PARTICLES,
  STORAGE_KEY,
  autoInitHolidayEffects,
  computeFlakeCount,
  computeWind,
  createBurst,
  createParticles,
  drawScene,
  ensureStylesheet,
  initHolidayEffects,
  resolveInitialState,
  selectPalette,
  stepBursts,
  stepParticles,
} from '../scripts/holiday.js';

const ROOT_DIR = path.resolve(import.meta.dirname, '..');

function makeDomNode(tag, { hasHeader = false, withContext = true, hasToggle = false } = {}) {
  const attrs = new Map();
  const listeners = new Map();
  const children = [];
  const node = {
    tagName: tag.toUpperCase(),
    className: '',
    rel: '',
    href: '',
    hidden: false,
    dataset: {},
    children,
    classList: {
      add(...names) {
        node.className = `${node.className} ${names.join(' ')}`.trim();
      },
    },
    appendChild(child) {
      children.push(child);
      return child;
    },
    setAttribute(k, v) {
      attrs.set(k, String(v));
    },
    getAttribute(k) {
      return attrs.get(k) ?? null;
    },
    addEventListener(type, fn) {
      listeners.set(type, fn);
    },
    removeEventListener(type, fn) {
      if (listeners.get(type) === fn) listeners.delete(type);
    },
    trigger(type, ev = {}) {
      const fn = listeners.get(type);
      if (fn) fn(ev);
    },
    closest() {
      return null;
    },
    getContext() {
      return withContext
        ? {
            setTransform() {},
            clearRect() {},
            save() {},
            restore() {},
            translate() {},
            rotate() {},
            beginPath() {},
            moveTo() {},
            lineTo() {},
            quadraticCurveTo() {},
            arc() {},
            stroke() {},
            fill() {},
            createRadialGradient: () => ({ addColorStop() {} }),
          }
        : null;
    },
  };
  void hasHeader;
  void hasToggle;
  return node;
}

function createEnv({
  readyState = 'complete',
  hasHead = true,
  hasHeader = true,
  existingToggle = false,
  existingCss = false,
  saved = null,
  reducedMotion = false,
  prefersDark = false,
  omitMatchMedia = false,
  mediaWithoutEvents = false,
  withContext = true,
  withRaf = true,
  withCancelRaf = true,
  throwStorage = false,
  hidden = false,
  dpr = 2,
} = {}) {
  const docListeners = new Map();
  const winListeners = new Map();
  const darkListeners = [];
  const motionListeners = [];
  const storage = new Map();
  if (saved !== null) storage.set(STORAGE_KEY, saved);

  const root = makeDomNode('html');
  const head = hasHead ? makeDomNode('head') : null;
  const body = makeDomNode('body');
  const header = hasHeader ? makeDomNode('header') : null;

  const doc = {
    readyState,
    hidden,
    documentElement: root,
    head,
    body,
    querySelector(sel) {
      if (sel === '.site-header') return header;
      if (sel === '.holiday-toggle') return existingToggle ? makeDomNode('button') : null;
      if (sel === '[data-holiday-css="1"]') return existingCss ? makeDomNode('link') : null;
      return null;
    },
    createElement: (tag) => makeDomNode(tag, { withContext }),
    createElementNS: (_ns, tag) => makeDomNode(tag, { withContext }),
    addEventListener(type, fn) {
      docListeners.set(type, fn);
    },
    removeEventListener(type, fn) {
      if (docListeners.get(type) === fn) docListeners.delete(type);
    },
    trigger(type, ev = {}) {
      const fn = docListeners.get(type);
      if (fn) fn(ev);
    },
  };

  const rafQueue = [];
  let rafSeq = 0;

  const win = {
    innerWidth: 1280,
    innerHeight: 720,
    devicePixelRatio: dpr,
    localStorage: {
      getItem(k) {
        if (throwStorage) throw new Error('blocked');
        return storage.get(k) ?? null;
      },
      setItem(k, v) {
        if (throwStorage) throw new Error('quota');
        storage.set(k, v);
      },
    },
    matchMedia: omitMatchMedia
      ? undefined
      : (query) => {
          const isReduced = query.includes('prefers-reduced-motion');
          const matches = isReduced ? reducedMotion : prefersDark;
          if (mediaWithoutEvents) {
            return { matches };
          }
          return {
            matches,
            addEventListener(_t, fn) {
              if (isReduced) motionListeners.push(fn);
              else darkListeners.push(fn);
            },
            removeEventListener() {},
          };
        },
    requestAnimationFrame: withRaf
      ? (fn) => {
          rafSeq += 1;
          rafQueue.push(fn);
          return rafSeq;
        }
      : undefined,
    cancelAnimationFrame: withCancelRaf ? () => {} : undefined,
    addEventListener(type, fn) {
      winListeners.set(type, fn);
    },
    removeEventListener(type, fn) {
      if (winListeners.get(type) === fn) winListeners.delete(type);
    },
    trigger(type, ev = {}) {
      const fn = winListeners.get(type);
      if (fn) fn(ev);
    },
  };

  return {
    doc,
    win,
    root,
    head,
    body,
    header,
    storage,
    rafQueue,
    triggerDark: (matches) => darkListeners.forEach((fn) => fn({ matches })),
    triggerMotion: (matches) => motionListeners.forEach((fn) => fn({ matches })),
  };
}

test('resolveInitialState, computeFlakeCount, selectPalette и computeWind', () => {
  assert.deepEqual(resolveInitialState('on', true), { enabled: true, forced: true });
  assert.deepEqual(resolveInitialState('off', false), { enabled: false, forced: false });
  assert.deepEqual(resolveInitialState(null, false), { enabled: true, forced: false });
  assert.deepEqual(resolveInitialState(null, true), { enabled: false, forced: false });

  assert.equal(computeFlakeCount(0, 0), 30);
  assert.equal(computeFlakeCount(1280, 800), 57);
  assert.equal(computeFlakeCount(4000, 3000), 96);

  const dark = selectPalette(true);
  const light = selectPalette(false);
  assert.equal(dark.isDark, true);
  assert.equal(light.isDark, false);
  assert.notDeepEqual(dark.bokehWarm, light.bokehWarm);

  assert.ok(Number.isFinite(computeWind(0)));
  assert.ok(Number.isFinite(computeWind(Number.NaN, Number.NaN)));
  assert.ok(Math.abs(computeWind(2, 12) - computeWind(0, 0)) > 0.1);
});

test('createParticles, stepParticles, createBurst, stepBursts и drawScene', () => {
  let seed = 0.2;
  const rng = () => {
    seed = (seed * 9301 + 49297) % 233280;
    return seed / 233280;
  };
  assert.deepEqual(createParticles(800, 600, 0, rng), []);
  const particles = createParticles(0, 0, 12, rng);
  assert.ok(particles.some((p) => p.kind === 'snow' && p.layer === 'near'));
  assert.ok(particles.some((p) => p.kind === 'snow' && p.layer === 'mid'));
  assert.ok(particles.some((p) => p.kind === 'snow' && p.layer === 'far'));
  assert.ok(particles.some((p) => p.kind === 'sparkle'));
  assert.ok(particles.some((p) => p.kind === 'bokeh' && p.warm));
  assert.ok(particles.some((p) => p.kind === 'bokeh' && !p.warm));

  const wrap = [
    { kind: 'snow', layer: 'near', x: 850, y: 650, radius: 4, vx: 100, vy: 200, swayAmp: 0, swayFreq: 1, phase: 0, rot: 0, vRot: 1, alphaWeight: 0.8 },
    { kind: 'sparkle', layer: 'glow', x: -20, y: -20, radius: 3, vx: -50, vy: -50, swayAmp: 0, swayFreq: 1, phase: 0, rot: 0, vRot: 0, alphaWeight: 0.7 },
    { kind: 'bokeh', layer: 'bokeh', warm: true, x: 830, y: 100, radius: 16, vx: 50, vy: -1, swayAmp: 0, swayFreq: 1, phase: 0, rot: 0, vRot: 0, alphaWeight: 0.6 },
    { kind: 'snow', layer: 'mid', x: 100, y: 100, radius: 2, vx: 1, vy: 1, swayAmp: 0, swayFreq: 1, phase: 0, rot: 0, vRot: 0, alphaWeight: 0.5 },
    { kind: 'snow', layer: 'far', x: 100, y: 100, radius: 1, vx: 1, vy: 1, swayAmp: 0, swayFreq: 1, phase: 0, rot: 0, vRot: 0, alphaWeight: 0.4 },
  ];
  stepParticles(wrap, 0.05, Number.NaN, Number.NaN, 800, 600);
  assert.ok(wrap[0].y < 0);
  assert.ok(wrap[1].x > 800 && wrap[1].y > 600);
  assert.ok(wrap[2].x < 0);
  stepParticles(wrap, Number.NaN, 0, 0, 0, 0);

  const finiteBurst = createBurst(120, 180, 4, () => 0.5);
  assert.equal(finiteBurst.length, 4);
  const burst = createBurst(Number.NaN, Number.NaN, 14, () => 0.5);
  assert.equal(burst.length, 14);
  const moved = stepBursts(burst, 0.04);
  assert.equal(stepBursts([], Number.NaN).length, 0);
  assert.equal(moved.length, 14);
  let dead = moved;
  for (let i = 0; i < 40; i += 1) {
    dead = stepBursts(dead, 0.05);
  }
  assert.equal(dead.length, 0);

  const ctx = makeDomNode('canvas').getContext('2d');
  drawScene(ctx, 800, 600, particles, 1.0, selectPalette(true), moved);
  drawScene(ctx, 800, 600, particles, 1.0, selectPalette(false));
});

test('ensureStylesheet и autoInitHolidayEffects обрабатывают все пути инициализации', () => {
  assert.equal(ensureStylesheet({}), null);
  const noHeadEnv = createEnv({ hasHead: false });
  const attachedToRoot = ensureStylesheet(noHeadEnv.doc, '/custom.css');
  assert.equal(attachedToRoot.href, '/custom.css');
  assert.ok(noHeadEnv.root.children.includes(attachedToRoot));

  const alreadyCssEnv = createEnv({ existingCss: true });
  assert.equal(ensureStylesheet(alreadyCssEnv.doc), null);

  assert.equal(autoInitHolidayEffects(null, null), null);
  const loadingEnv = createEnv({ readyState: 'loading' });
  assert.equal(autoInitHolidayEffects(loadingEnv.doc, loadingEnv.win), null);
  loadingEnv.doc.trigger('DOMContentLoaded');
  assert.ok(loadingEnv.body.children.some((c) => c.className === 'holiday-toggle'));

  const completeEnv = createEnv({ readyState: 'complete' });
  const ctrl = autoInitHolidayEffects(completeEnv.doc, completeEnv.win);
  assert.equal(ctrl.isEnabled(), true);
  ctrl.destroy();
  assert.equal(HOLIDAY_CSS_URL, '/scripts/holiday.css');
});

test('initHolidayEffects управляет сценой, темой, кликами, размером окна и очисткой', () => {
  assert.equal(initHolidayEffects(null, null), null);
  assert.equal(initHolidayEffects({ documentElement: null }, {}), null);
  assert.equal(initHolidayEffects(createEnv({ existingToggle: true }).doc, createEnv().win), null);

  const env = createEnv({ prefersDark: true });
  const ctrl = initHolidayEffects(env.doc, env.win, () => 0.4);
  assert.equal(ctrl.isEnabled(), true);
  assert.ok(env.head.children.some((c) => c.rel === 'stylesheet'));
  assert.ok(env.header.children.some((c) => c.className === 'holiday-garland'));

  const toggleBtn = env.body.children.find((c) => c.className === 'holiday-toggle');

  env.win.trigger('pointermove', { clientX: 900 });
  for (let i = 0; i < 8; i += 1) {
    env.win.trigger('pointerdown', { clientX: 250, clientY: 160, target: { closest: () => null } });
  }
  env.win.trigger('pointerdown', { clientX: 10, clientY: 10, target: { closest: () => toggleBtn } });

  env.rafQueue.shift()?.(1000);
  env.rafQueue.shift()?.(1016);

  env.win.innerWidth = 3840;
  env.win.innerHeight = 2160;
  env.win.trigger('resize');

  env.triggerDark(false);
  env.triggerMotion(true);
  assert.equal(ctrl.isEnabled(), false);
  env.triggerMotion(false);
  assert.equal(ctrl.isEnabled(), true);

  const stale = env.rafQueue.shift();
  toggleBtn.trigger('click');
  assert.equal(ctrl.isEnabled(), false);
  stale?.(1032);
  env.triggerDark(true);
  env.win.trigger('pointermove', { clientX: 100 });
  env.win.trigger('pointerdown', { clientX: 100, clientY: 100 });
  env.win.trigger('resize');

  env.doc.hidden = true;
  env.doc.trigger('visibilitychange');
  env.doc.hidden = false;
  toggleBtn.trigger('click');
  assert.equal(ctrl.isEnabled(), true);
  env.triggerMotion(true);
  assert.equal(ctrl.isEnabled(), true);
  ctrl.destroy();

  const degraded = createEnv({
    hasHeader: false,
    omitMatchMedia: true,
    withContext: false,
    withRaf: false,
    withCancelRaf: false,
    throwStorage: true,
    dpr: 0,
  });
  degraded.win.innerWidth = 0;
  degraded.win.innerHeight = 0;
  const degradedCtrl = initHolidayEffects(degraded.doc, degraded.win, () => 0.3);
  assert.equal(degradedCtrl.isEnabled(), true);
  assert.ok(degraded.body.children.some((c) => c.className.includes('holiday-garland--fixed')));
  degraded.win.trigger('resize');
  degraded.body.children.find((c) => c.className === 'holiday-toggle').trigger('click');
  assert.equal(degradedCtrl.isEnabled(), false);
  degradedCtrl.destroy();

  const savedOff = createEnv({
    saved: 'off',
    mediaWithoutEvents: true,
    hidden: true,
  });
  const savedOffCtrl = initHolidayEffects(savedOff.doc, savedOff.win);
  assert.equal(savedOffCtrl.isEnabled(), false);
  savedOffCtrl.destroy();
  assert.equal(MAX_BURST_PARTICLES, 90);
});

test('праздничные ассеты для osancara.com строго соответствуют CSP', () => {
  const jsSource = fs.readFileSync(path.join(ROOT_DIR, 'scripts/holiday.js'), 'utf8');
  const cssSource = fs.readFileSync(path.join(ROOT_DIR, 'scripts/holiday.css'), 'utf8');
  for (const forbidden of [
    'innerHTML',
    'outerHTML',
    'insertAdjacentHTML',
    '.style.',
    'data:image/',
    'eval(',
    'new Function',
  ]) {
    assert.equal(jsSource.includes(forbidden), false, forbidden);
  }
  assert.equal(cssSource.includes('data:image/'), false);
  assert.equal(cssSource.includes('expression('), false);
});
