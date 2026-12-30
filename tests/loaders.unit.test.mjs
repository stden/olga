import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { test } from 'node:test';
import { Script, constants } from 'node:vm';

function browserScript(name) {
  const url = new URL('../scripts/' + name, import.meta.url);
  return new Script(readFileSync(url, 'utf8'), {
    filename: url.href,
    importModuleDynamically: constants.USE_MAIN_CONTEXT_DEFAULT_LOADER,
  });
}

const analytics = browserScript('analytics.js');
const toolsLoader = browserScript('tools-loader.js');

function analyticsPage(readyState, clarity) {
  const frames = [];
  const timers = [];
  const scripts = [];
  const window = Object.assign(new globalThis.EventTarget(), {
    clarity,
    requestAnimationFrame: callback => frames.push(callback),
    setTimeout: callback => timers.push(callback),
  });
  const document = {
    readyState,
    createElement: tag => ({ tag }),
    head: { append: script => scripts.push(script) },
  };
  analytics.runInNewContext({ window, document });
  return { window, frames, timers, scripts };
}

test('a description tag without content stays empty on unknown anchors', async (t) => {
  t.after(() => { delete globalThis.document; });
  const attributes = new Map();
  const description = {
    getAttribute: (name) => attributes.get(name) ?? null,
    setAttribute: (name, value) => attributes.set(name, value),
  };
  globalThis.document = {
    title: 'Курс',
    querySelector: (selector) => selector === 'meta[name="description"]' ? description : null,
    getElementById: () => null,
  };
  const { updateHashMetadata } = await import('../scripts/section-meta.js');
  updateHashMetadata('#unknown');
  assert.equal(description.getAttribute('content'), null);
  updateHashMetadata('#faq');
  assert.match(description.getAttribute('content'), /Ответы на частые вопросы/);
});

test('analytics waits for load, one paint and a timer before queuing Clarity calls', () => {
  const { window, frames, timers, scripts } = analyticsPage('interactive');
  assert.equal(frames.length, 0);
  window.dispatchEvent(new Event('load'));
  window.dispatchEvent(new Event('load'));
  assert.equal(frames.length, 1);
  assert.equal(timers.length, 0);
  frames.shift()();
  assert.equal(scripts.length, 0);
  timers.shift()();
  assert.equal(scripts.length, 1);
  assert.equal(scripts[0].tag, 'script');
  assert.match(scripts[0].src, /^https:\/\/www\.clarity\.ms\/tag\/\w+$/);
  assert.equal(scripts[0].async, true);
  assert.equal(scripts[0].fetchPriority, 'low');
  window.clarity('event', 'lesson');
  assert.deepEqual([...window.clarity.q[0]], ['event', 'lesson']);
});

test('analytics on a loaded page preserves an existing Clarity instance', () => {
  const clarity = () => {};
  const { window, frames, timers, scripts } = analyticsPage('complete', clarity);
  frames.shift()();
  timers.shift()();
  assert.equal(window.clarity, clarity);
  assert.equal(scripts.length, 0);
});

function toolsPage(t, targets, withObserver = true) {
  const requests = [];
  // Resolve the browser's root-relative import without running the widget bundle.
  const hooks = registerHooks({
    resolve(specifier, context, next) {
      if (specifier !== '/tools.js') return next(specifier, context);
      requests.push(specifier);
      return { shortCircuit: true, url: 'data:text/javascript,' };
    },
  });
  t.after(() => hooks.deregister());
  const document = {
    querySelectorAll(selector) {
      assert.equal(selector, '[data-body-quiz], [data-breath-timer]');
      return targets;
    },
  };
  const page = { requests, observed: [], disconnected: false };
  class IntersectionObserver {
    constructor(callback, options) {
      page.notify = callback;
      page.margin = options.rootMargin;
    }
    observe(target) { page.observed.push(target); }
    disconnect() { page.disconnected = true; }
  }
  const window = withObserver ? { IntersectionObserver } : {};
  toolsLoader.runInNewContext({ window, document, ...window });
  return page;
}

test('tools wait for the first nearby widget, then stop observing and load once', t => {
  const targets = [{ id: 'quiz' }, { id: 'timer' }];
  const page = toolsPage(t, targets);
  assert.deepEqual(page.observed, targets);
  assert.equal(page.margin, '400px');
  page.notify([{ isIntersecting: false }]);
  assert.equal(page.disconnected, false);
  assert.deepEqual(page.requests, []);
  page.notify([{ isIntersecting: false }, { isIntersecting: true }]);
  assert.equal(page.disconnected, true);
  assert.deepEqual(page.requests, ['/tools.js']);
});

test('tools load immediately without IntersectionObserver', t => {
  const page = toolsPage(t, [{}], false);
  assert.deepEqual(page.requests, ['/tools.js']);
});

test('pages without widgets skip observation and imports', t => {
  const page = toolsPage(t, []);
  assert.equal(page.notify, undefined);
  assert.deepEqual(page.requests, []);
});
