import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';

// These modules read the page at import time. Keep this page isolated from the homepage tests.
afterEach(() => {
  delete globalThis.document;
  delete globalThis.window;
});

test('lazy media keeps the original audio deferred when IntersectionObserver is unavailable', async () => {
  const audio = { dataset: { src: '/a.mp3' } };
  globalThis.window = {};
  globalThis.document = {
    querySelectorAll: (selector) => selector.includes('audio[data-src]') ? [audio] : [],
  };
  await import('../scripts/lazy-media.js');
  assert.equal(audio.src, undefined);
  assert.equal(audio.dataset.src, '/a.mp3');
});

test('section metadata falls back to the original page title without meta tags', async () => {
  globalThis.document = {
    title: 'Курс',
    querySelector: () => null,
    getElementById: () => null,
  };
  const { updateHashMetadata } = await import('../scripts/section-meta.js');
  updateHashMetadata('#faq');
  assert.match(document.title, /Частые вопросы/);
  updateHashMetadata('#unknown');
  assert.equal(document.title, 'Курс');
});

test('a breathing timer loaded after DOMContentLoaded renders immediately', async () => {
  const timer = {
    getAttribute: () => '4-4-4-4',
    replaceChildren(...nodes) { this.children = nodes; },
  };
  globalThis.document = {
    readyState: 'complete',
    querySelectorAll: (selector) => selector === '[data-breath-timer]' ? [timer] : [],
    createElement() {
      return {
        children: [],
        classList: { toggle() {} },
        appendChild(node) { this.children.push(node); },
        addEventListener() {},
        setAttribute() {},
      };
    },
  };
  await import('../tools.js');
  const readout = timer.children.find((node) => node.className === 'related-box');
  assert.match(readout.children[0].textContent, /4-4-4-4/);
  assert.equal(readout.children[1].textContent, 'Осталось: 4 сек.');
});
