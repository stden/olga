import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { setImmediate } from 'node:timers';

function toCamelDataKey(attrName) {
  return attrName
    .slice(5)
    .replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());
}

class MockClassList {
  constructor(initial = []) {
    this.set = new Set(initial.filter(Boolean));
  }

  add(...names) {
    for (const n of names) {
      if (n) this.set.add(n);
    }
  }

  remove(...names) {
    for (const n of names) {
      this.set.delete(n);
    }
  }

  contains(name) {
    return this.set.has(name);
  }

  toggle(name, force) {
    const shouldHave = force === undefined ? !this.set.has(name) : Boolean(force);
    if (shouldHave) {
      this.set.add(name);
    } else {
      this.set.delete(name);
    }
    return shouldHave;
  }
}

class MockElement {
  constructor(tagName, opts = {}) {
    this.tagName = String(tagName).toUpperCase();
    this.id = opts.id ?? '';
    this.classList = new MockClassList((opts.className ?? '').split(/\s+/));
    this.dataset = { ...opts.dataset };
    this.attrs = new Map(Object.entries(opts.attrs ?? {}));
    for (const [k, v] of Object.entries(this.dataset)) {
      const kebab = 'data-' + k.replace(/[A-Z]/g, (m) => `-${m.toLowerCase()}`);
      if (!this.attrs.has(kebab)) this.attrs.set(kebab, String(v));
    }
    this.textContent = opts.textContent === undefined ? '' : opts.textContent;
    this.value = opts.value ?? '';
    this.hash = opts.hash ?? '';
    this.href = opts.href ?? '';
    this.open = Boolean(opts.open);
    this.children = [];
    this.listeners = new Map();
    this.focused = 0;
    this.scrolled = 0;
    if (opts.load) this.load = opts.load;
    if (opts.play) this.play = opts.play;
    for (const child of opts.children ?? []) {
      this.appendChild(child);
    }
  }

  get className() {
    return Array.from(this.classList.set).join(' ');
  }

  set className(val) {
    this.classList = new MockClassList(String(val || '').split(/\s+/));
  }

  setAttribute(name, val) {
    const str = String(val);
    this.attrs.set(name, str);
    if (name === 'id') this.id = str;
    if (name === 'src') this.src = str;
    if (name.startsWith('data-')) {
      this.dataset[toCamelDataKey(name)] = str;
    }
  }

  getAttribute(name) {
    if (name === 'id' && this.id) return this.id;
    return this.attrs.has(name) ? this.attrs.get(name) : null;
  }

  removeAttribute(name) {
    this.attrs.delete(name);
    if (name.startsWith('data-')) {
      delete this.dataset[toCamelDataKey(name)];
    }
  }

  appendChild(child) {
    this.children.push(child);
    return child;
  }

  replaceChildren(...nodes) {
    this.children = [...nodes];
  }

  addEventListener(type, fn) {
    let list = this.listeners.get(type);
    if (!list) {
      list = [];
      this.listeners.set(type, list);
    }
    list.push(fn);
  }

  dispatch(type, event = {}) {
    const list = this.listeners.get(type) ?? [];
    for (const fn of list) {
      fn(event);
    }
  }

  click() {
    this.dispatch('click', { preventDefault() {} });
  }

  focus() {
    this.focused += 1;
  }

  scrollIntoView() {
    this.scrolled += 1;
  }

  matches(selector) {
    for (const part of selector.split(',').map((s) => s.trim())) {
      if (this.matchesSingle(part)) return true;
    }
    return false;
  }

  matchesSingle(sel) {
    if (sel === 'a[href^="#"]') {
      const h = this.attrs.get('href') ?? this.href ?? '';
      return this.tagName === 'A' && h.startsWith('#');
    }
    const tagAttr = sel.match(/^([a-z0-9]+)?(?:\.([a-z0-9_-]+))?(?:\[([a-z0-9_-]+)(?:="([^"]*)")?\])?$/i);
    if (!tagAttr) return false;
    const [, tag, cls, attrName, attrVal] = tagAttr;
    if (tag && this.tagName !== tag.toUpperCase()) return false;
    if (cls && !this.classList.contains(cls)) return false;
    if (attrName) {
      const has = this.attrs.has(attrName);
      if (!has) return false;
      if (attrVal !== undefined && this.attrs.get(attrName) !== attrVal) return false;
    }
    return true;
  }

  querySelectorAll(selector) {
    const out = [];
    const visit = (node) => {
      for (const child of node.children) {
        if (child.matches(selector)) out.push(child);
        visit(child);
      }
    };
    visit(this);
    return out;
  }

  querySelector(selector) {
    return this.querySelectorAll(selector)[0] ?? null;
  }
}

// Simulate page reinitialization with the same window and document.
const persistentDocListeners = new Map();
const persistentWinListeners = new Map();
let activeRoot = new MockElement('html');
let activeOnCreateElement = null;
const rafQueue = [];
const intervals = new Map();
let nextTimerId = 1;
const observers = [];
const historyCalls = [];

const sharedDoc = {
  readyState: 'loading',
  title: 'Ольга Санкара — Главная',
  createElement(tag) {
    const el = new MockElement(tag);
    if (activeOnCreateElement) activeOnCreateElement(el);
    return el;
  },
  getElementById(id) {
    let found = null;
    const visit = (node) => {
      for (const child of node.children) {
        if (child.id === id) {
          found = child;
          return;
        }
        visit(child);
        if (found) return;
      }
    };
    visit(activeRoot);
    return found;
  },
  querySelectorAll(sel) {
    return activeRoot.querySelectorAll(sel);
  },
  querySelector(sel) {
    return activeRoot.querySelector(sel);
  },
  addEventListener(type, fn) {
    const list = persistentDocListeners.get(type) ?? [];
    list.push(fn);
    persistentDocListeners.set(type, list);
  },
  dispatch(type, event) {
    for (const fn of persistentDocListeners.get(type) ?? []) fn(event);
  },
};

const sharedWin = {
  location: { hash: '', pathname: '/' },
  history: null,
  IntersectionObserver: undefined,
  AudioContext: undefined,
  webkitAudioContext: undefined,
  requestAnimationFrame(cb) {
    rafQueue.push(cb);
    return rafQueue.length;
  },
  setInterval(cb, _ms) {
    const id = nextTimerId;
    nextTimerId += 1;
    intervals.set(id, cb);
    return id;
  },
  clearInterval(id) {
    intervals.delete(id);
  },
  addEventListener(type, fn) {
    const list = persistentWinListeners.get(type) ?? [];
    list.push(fn);
    persistentWinListeners.set(type, list);
  },
  dispatch(type) {
    for (const fn of [...(persistentWinListeners.get(type) ?? [])]) fn();
  },
};

globalThis.document = sharedDoc;
globalThis.window = sharedWin;

function resetDomEnv(options = {}) {
  activeRoot = new MockElement('html', { children: options.elements ?? [] });
  activeOnCreateElement = options.onCreateElement ?? null;
  rafQueue.length = 0;
  intervals.clear();
  observers.length = 0;
  historyCalls.length = 0;
  // Keep the module initialization hooks, but discard handlers for the previous page.
  persistentDocListeners.delete('click');
  persistentWinListeners.delete('hashchange');
  persistentWinListeners.delete('popstate');

  sharedDoc.title = options.title ?? 'Ольга Санкара — Главная';
  sharedWin.location = {
    hash: options.hash ?? '',
    pathname: options.pathname ?? '/',
  };
  sharedWin.history =
    options.history === false
      ? null
      : {
          replaceState(state, unused, url) {
            historyCalls.push(url);
            if (typeof url === 'string' && url.startsWith('#')) {
              sharedWin.location.hash = url;
            }
          },
        };

  if (options.intersectionObserver === false) {
    sharedWin.IntersectionObserver = undefined;
  } else {
    sharedWin.IntersectionObserver = class {
      constructor(cb, ioOpts) {
        this.cb = cb;
        this.opts = ioOpts;
        this.observed = new Set();
        observers.push(this);
      }

      observe(el) {
        this.observed.add(el);
      }

      unobserve(el) {
        this.observed.delete(el);
      }
    };
  }

  sharedWin.AudioContext = options.AudioContext;
  sharedWin.webkitAudioContext = options.webkitAudioContext;
}

function flushRaf() {
  const pending = rafQueue.splice(0, rafQueue.length);
  for (const cb of pending) cb();
}

function makeLessonCard({
  id = '',
  category = '',
  search = '',
  textContent = 'текст',
  title = 'Урок',
  badge = 'Урок 1',
  summary = 'Краткое описание',
  withDetails = true,
} = {}) {
  const children = [];
  if (title !== false) {
    children.push(new MockElement('h3', { textContent: title }));
  }
  if (badge !== false) {
    children.push(new MockElement('span', { className: 'lesson-badge', textContent: badge }));
  }
  if (summary !== false) {
    children.push(new MockElement('p', { className: 'card-summary', textContent: summary }));
  }
  if (withDetails) {
    children.push(new MockElement('details'));
  }
  return new MockElement('article', {
    id,
    className: 'lesson-card',
    dataset: {
      ...(category ? { category } : {}),
      ...(search ? { search } : {}),
    },
    textContent,
    children,
  });
}

describe('Frontend unit coverage for app.js and tools.js', () => {
  test('app.js covers lazy media, IntersectionObserver, catalog filters, pluralization, and History/meta sync', async () => {
    // 1. Initial import on a page without lesson cards.
    resetDomEnv({ elements: [] });
    await import('../scripts/home.js');

    // 2. Full homepage with lazy media facades, deferred audio/video/iframe, filters, search, anchors & history
    let audioLoadCalls = 0;
    const deferredAudio = new MockElement('audio', {
      dataset: { src: '/audio.mp3' },
      load() {
        audioLoadCalls += 1;
      },
      children: [
        new MockElement('source', { dataset: { src: '/audio-hq.mp3' } }),
        new MockElement('source', { attrs: { 'data-src': '' } }),
      ],
    });
    const deferredAudioNoLoad = new MockElement('audio', {
      dataset: { src: '/audio-noload.mp3' },
    });
    const deferredVideoNoSrc = new MockElement('video', {
      attrs: { 'data-src': '' },
    });
    const deferredIframe = new MockElement('iframe', {
      dataset: { src: '/embed.html' },
    });

    const playBtnAudio = new MockElement('button', { attrs: { 'data-lazy-media-play': '' } });
    const facadeAudio = new MockElement('div', {
      attrs: { 'data-lazy-media': '' },
      dataset: { mediaSrc: '/p1.mp3' },
      children: [playBtnAudio],
    });
    const facadeVideoPoster = new MockElement('div', {
      attrs: { 'data-lazy-media': '' },
      dataset: {
        mediaKind: 'video',
        mediaSrc: '/v1.mp4',
        mediaTitle: 'Видео фасций',
        mediaPoster: '/poster.webp',
      },
    });
    const facadeVideoPlain = new MockElement('div', {
      attrs: { 'data-lazy-media': '' },
      dataset: { mediaKind: 'video', mediaSrc: '/v2.mp4' },
    });
    const facadeEmptySrc = new MockElement('div', {
      attrs: { 'data-lazy-media': '' },
    });

    const metaDesc = new MockElement('meta', {
      attrs: { name: 'description', content: 'Базовое описание курса' },
    });
    const ogTitle = new MockElement('meta', {
      attrs: { property: 'og:title', content: 'Базовый OG' },
    });
    const ogDesc = new MockElement('meta', {
      attrs: { property: 'og:description', content: 'Базовое OG описание' },
    });

    const searchInput = new MockElement('input', { id: 'catalog-search' });
    const clearBtn = new MockElement('button', { id: 'catalog-clear' });
    const controls = new MockElement('div', { id: 'catalog-controls' });
    const countEl = new MockElement('p', { id: 'catalog-count' });
    const emptyEl = new MockElement('div', { id: 'catalog-empty' });
    const toggleAllBtn = new MockElement('button', { id: 'toggle-all' });
    const homeSearchInput = new MockElement('input', { id: 'home-search-query', value: 'фасции' });
    const homeSearch = new MockElement('form', { id: 'practice-search', children: [homeSearchInput] });

    const pillAll = new MockElement('button', { attrs: { 'data-filter': '' } });
    const pillIntro = new MockElement('button', { dataset: { filter: 'intro' } });
    const systemsLabel = new MockElement('span', { className: 'topic-label' });
    systemsLabel.firstChild = { textContent: 'Познание тела ' };
    const topicSystems = new MockElement('button', {
      className: 'topic-card',
      dataset: { filter: 'systems' },
      children: [systemsLabel],
    });

    const card1 = makeLessonCard({
      id: 'fastsii',
      category: 'systems',
      search: 'фасции слепые зоны',
      title: 'Фасции',
      badge: 'Урок 6',
      summary: 'Работа с фасциями',
      withDetails: true,
    });
    const card2 = makeLessonCard({
      id: 'kontakt',
      category: 'intro',
      search: 'контакт',
      title: 'Контакт',
      badge: false,
      summary: false,
      withDetails: false,
    });
    const card3 = makeLessonCard({
      id: '',
      category: '',
      search: '',
      textContent: null,
      title: false,
      badge: null,
      summary: null,
      withDetails: true,
    });
    const card4 = makeLessonCard({
      id: 'empty-title',
      title: null,
      badge: null,
      summary: null,
    });
    const nonCardTarget = new MockElement('section', { id: 'daily' });
    const header = new MockElement('header', { className: 'site-header' });

    const linkTop = new MockElement('a', { attrs: { href: '#' }, hash: '#' });
    const linkDaily = new MockElement('a', { attrs: { href: '#daily' }, hash: '#daily' });
    const linkMissing = new MockElement('a', { attrs: { href: '#missing' }, hash: '#missing' });
    const linkCard1 = new MockElement('a', { attrs: { href: '#fastsii' }, hash: '#fastsii' });
    const linkUnknown = new MockElement('a', { attrs: { href: '#unknown-sec' }, hash: '#unknown-sec' });

    let playMode = 0;
    resetDomEnv({
      hash: '#fastsii',
      onCreateElement(el) {
        if (el.tagName === 'AUDIO' || el.tagName === 'VIDEO') {
          el.play = () => {
            playMode += 1;
            if (playMode === 1) return Promise.reject(new Error('autoplay blocked'));
            if (playMode === 2) return undefined;
            return {};
          };
        }
      },
      elements: [
        deferredAudio,
        deferredAudioNoLoad,
        deferredVideoNoSrc,
        deferredIframe,
        facadeAudio,
        facadeVideoPoster,
        facadeVideoPlain,
        facadeEmptySrc,
        metaDesc,
        ogTitle,
        ogDesc,
        searchInput,
        clearBtn,
        controls,
        countEl,
        emptyEl,
        toggleAllBtn,
        homeSearch,
        pillAll,
        pillIntro,
        topicSystems,
        card1,
        card2,
        card3,
        card4,
        nonCardTarget,
        header,
        linkTop,
        linkDaily,
        linkMissing,
        linkCard1,
        linkUnknown,
      ],
    });

    sharedWin.dispatch('olga:reinit');
    await import('../scripts/lazy-media.js');
    await import('../scripts/section-meta.js');
    assert.equal(sharedDoc.title, 'Фасции (Урок 6) — курс Ольги Санкара');
    assert.equal(ogTitle.getAttribute('content'), sharedDoc.title);
    assert.equal(metaDesc.getAttribute('content'), 'Работа с фасциями');
    assert.equal(ogDesc.getAttribute('content'), 'Работа с фасциями');
    assert.equal(observers.length, 1);
    observers[0].cb([
      { isIntersecting: false, target: deferredAudio },
      { isIntersecting: true, target: deferredAudio },
      { isIntersecting: true, target: deferredAudio },
      { isIntersecting: true, target: deferredAudioNoLoad },
      { isIntersecting: true, target: deferredVideoNoSrc },
      { isIntersecting: true, target: deferredIframe },
    ]);
    assert.equal(deferredAudio.getAttribute('src'), '/audio.mp3');
    assert.ok(audioLoadCalls >= 2);
    assert.equal(deferredAudioNoLoad.getAttribute('src'), '/audio-noload.mp3');
    assert.equal(deferredIframe.getAttribute('src'), '/embed.html');

    playBtnAudio.click();
    playBtnAudio.click();
    await new Promise((r) => setTimeout(r, 0));
    assert.equal(facadeAudio.children.length, 2);
    assert.equal(playBtnAudio.classList.contains('is-hidden'), true);

    facadeVideoPoster.click();
    assert.equal(facadeVideoPoster.children[0].poster, '/poster.webp');
    assert.equal(facadeVideoPoster.children[0].playsInline, true);

    facadeVideoPlain.click();
    assert.equal(facadeVideoPlain.children.length, 1);

    facadeEmptySrc.click();
    assert.equal(facadeEmptySrc.children.length, 0);

    topicSystems.click();
    assert.ok(historyCalls.includes('#catalog'));
    assert.equal(card2.classList.contains('is-hidden'), true);
    assert.equal(countEl.textContent, 'Познание тела · Показано 1 из 4 раздела');
    searchInput.value = 'несуществующий';
    searchInput.dispatch('input');
    flushRaf();
    assert.equal(countEl.textContent, 'Познание тела · Показано 0 из 4 раздела');

    pillIntro.click();
    assert.equal(card1.classList.contains('is-hidden'), true);
    assert.equal(card2.classList.contains('is-hidden'), false);

    linkCard1.click();
    assert.equal(card1.classList.contains('is-hidden'), false);
    linkCard1.click();
    linkDaily.click();
    sharedWin.location.hash = linkDaily.hash;
    sharedWin.dispatch('hashchange');
    await new Promise((resolve) => setImmediate(resolve));
    assert.ok(sharedDoc.title.includes('5 ежедневных'));
    linkMissing.click();
    linkUnknown.click();
    linkTop.click();

    let prevented = false;
    homeSearch.dispatch('submit', {
      preventDefault() {
        prevented = true;
      },
    });
    assert.equal(prevented, true);
    assert.equal(searchInput.value, 'фасции');

    searchInput.value = 'несуществующий';
    searchInput.dispatch('input');
    searchInput.dispatch('input');
    flushRaf();
    assert.equal(emptyEl.classList.contains('is-hidden'), false);

    clearBtn.click();
    assert.equal(searchInput.value, '');
    assert.equal(searchInput.focused, 1);

    pillIntro.click();
    toggleAllBtn.click();
    assert.equal(toggleAllBtn.textContent, 'Свернуть все описания');
    pillAll.click();
    toggleAllBtn.click();
    assert.equal(toggleAllBtn.textContent, 'Развернуть все описания');
    toggleAllBtn.click();
    assert.equal(card1.querySelector('details').open, true);

    pillIntro.click();
    sharedWin.location.hash = '#fastsii';
    sharedWin.dispatch('hashchange');
    assert.equal(card1.classList.contains('is-hidden'), false);

    sharedWin.location.hash = '#kontakt';
    sharedWin.dispatch('popstate');
    await new Promise((resolve) => setImmediate(resolve));
    assert.equal(sharedDoc.title, 'Контакт — курс Ольги Санкара');
    assert.equal(ogDesc.getAttribute('content'), 'Базовое описание курса');

    sharedWin.location.hash = '#daily';
    sharedWin.dispatch('hashchange');

    sharedWin.location.hash = '#does-not-exist';
    sharedWin.dispatch('hashchange');

    sharedWin.location.hash = '';
    sharedWin.dispatch('hashchange');
    await new Promise((resolve) => setImmediate(resolve));
    assert.equal(sharedDoc.title, 'Ольга Санкара — Главная');
    assert.equal(metaDesc.getAttribute('content'), 'Базовое описание курса');

    // 3. Sparse DOM without optional controls or window.history + pluralize branches (1, 11, 12, 22, 5)
    for (const count of [1, 11, 12, 22, 5]) {
      const cards = Array.from({ length: count }, (_, idx) =>
        makeLessonCard({ id: `c-${idx}`, category: idx === 0 ? 'systems' : 'intro' }),
      );
      const extraEls =
        count === 1
          ? [
              new MockElement('meta', { attrs: { name: 'description' } }),
              new MockElement('meta', { attrs: { property: 'og:description' } }),
              new MockElement('button', { className: 'topic-card', dataset: { filter: 'intro' } }),
              new MockElement('a', { attrs: { href: '#c-0' }, hash: '#c-0' }),
            ]
          : count === 11
            ? []
            : [new MockElement('p', { id: 'catalog-count' })];
      resetDomEnv({
        history: false,
        hash: count === 1 ? '#c-0' : '',
        elements: [...extraEls, ...cards],
      });
      sharedWin.dispatch('olga:reinit');
      if (count === 1) {
        extraEls[2].click();
        assert.equal(cards[0].classList.contains('is-hidden'), true);
        extraEls[3].click();
        assert.equal(cards[0].classList.contains('is-hidden'), false);
        extraEls[2].click();
        sharedWin.location.hash = '#c-0';
        sharedWin.dispatch('hashchange');
        assert.equal(cards[0].classList.contains('is-hidden'), false);
        sharedWin.location.hash = '#top';
        sharedWin.dispatch('hashchange');
      } else if (count === 12 || count === 5) {
        assert.ok(extraEls[0].textContent.endsWith(`${count} разделов`));
      } else if (count === 22) {
        assert.ok(extraEls[0].textContent.endsWith('22 раздела'));
      }
    }

    // 4. Single-card countEl check ("1 раздел") + home search submit without window.history & without meta tags
    const countOne = new MockElement('p', { id: 'catalog-count' });
    const sIn = new MockElement('input', { id: 'catalog-search' });
    const hIn = new MockElement('input', { id: 'home-search-query', value: 'тело' });
    const hForm = new MockElement('form', { id: 'practice-search', children: [hIn] });
    resetDomEnv({
      history: false,
      elements: [countOne, sIn, hForm, makeLessonCard({ id: 'l1' })],
    });
    sharedWin.dispatch('olga:reinit');
    assert.ok(countOne.textContent.endsWith('1 раздел'));
    hForm.dispatch('submit', { preventDefault() {} });
    assert.equal(sIn.value, 'тело');
  });

  test('legacy hashes and ordinary clicks reveal lessons hidden by search', async () => {
    resetDomEnv();
    await import('../app.js');
    const card = makeLessonCard({ id: 'kontakt' });
    card.setAttribute('data-legacy-ids', 'lesson-contact urok-1-kontakt-s-soboy');
    const details = card.querySelector('details');
    const search = new MockElement('input', { id: 'catalog-search', value: 'другое' });
    resetDomEnv({ elements: [search, card], hash: '#urok-1-kontakt-s-soboy' });
    sharedWin.dispatch('olga:reinit');
    assert.equal(search.value, '');
    assert.equal(card.scrolled, 1);
    assert.equal(details.open, true);

    details.open = false;
    search.value = 'другое';
    search.dispatch('input');
    flushRaf();
    const link = new MockElement('a', { href: '#kontakt', hash: '#kontakt' });
    const target = { closest: (selector) => link.matches(selector) ? link : null };
    const click = (options = {}) => sharedDoc.dispatch('click', { button: 0, target, ...options });
    click({ defaultPrevented: true });
    click({ button: 1 });
    click({ ctrlKey: true });
    click({ target: { closest: () => null } });
    link.target = '_blank';
    click();
    link.target = '';
    link.hash = '#missing';
    click();
    assert.equal(details.open, false);
    assert.equal(card.classList.contains('is-hidden'), true);

    link.hash = '#kontakt';
    click();
    assert.equal(search.value, '');
    assert.equal(card.classList.contains('is-hidden'), false);
    assert.equal(details.open, true);
  });

  test('tools.js covers breathing timer modes, WebAudio chimes/fallbacks, full cycle ticks, and body quiz routes', async () => {
    // Import tools.js once so all DOMContentLoaded dispatches merge into one V8 script coverage record
    resetDomEnv({ elements: [] });
    await import('../tools.js');

    // 1. Timer with invalid default mode (falls back to "even") & no WebAudio API + Quiz on "/"
    const timerEven = new MockElement('section', { attrs: { 'data-breath-timer': 'unknown' } });
    const timer478 = new MockElement('section', { attrs: { 'data-breath-timer': '4-7-8' } });
    const quizHome = new MockElement('section', { attrs: { 'data-body-quiz': '' } });

    resetDomEnv({
      pathname: '/',
      elements: [timerEven, timer478, quizHome],
    });
    sharedDoc.dispatch('DOMContentLoaded');

    assert.ok(timer478.querySelector('h3').textContent.includes('Дыхание 4-7-8'));

    const modePills = timerEven.querySelectorAll('.filter-pill');
    const soundBtn = modePills[3];
    soundBtn.click(); // soundOn = true, no AudioContext -> returns cleanly
    soundBtn.click(); // soundOn = false

    const actionBtns = timerEven.querySelectorAll('button');
    const startPauseBtn = actionBtns.find((b) => b.classList.contains('btn-primary'));
    const resetBtn = actionBtns.find((b) => b.classList.contains('btn-secondary'));

    resetBtn.click(); // timerId === null branch

    startPauseBtn.click();
    assert.equal(startPauseBtn.textContent, 'Пауза');
    const [timerId, tickFn] = Array.from(intervals.entries())[0];
    assert.ok(timerId >= 1);
    for (let t = 0; t < 8; t += 1) {
      tickFn();
    }
    assert.ok(timerEven.children[3].children[2].textContent.includes('1'));

    modePills[1].click();
    assert.equal(intervals.size, 0);

    startPauseBtn.click();
    assert.equal(intervals.size, 1);
    startPauseBtn.click();
    assert.equal(intervals.size, 0);

    const quizBars = quizHome.querySelectorAll('.filter-bar');
    assert.equal(quizBars.length, 6);
    for (let q = 0; q < 6; q += 1) {
      quizBars[q].children[0].click();
    }
    assert.ok(quizHome.querySelectorAll('a').some((a) => a.href === '/test-sistemy-tela/'));
    const quizReset = quizHome.querySelectorAll('button').find((b) => b.classList.contains('btn-secondary'));
    quizReset.click();
    assert.ok(quizHome.children[4].children[0].textContent.includes('Отвечено: 0 из 6'));

    // 2. WebAudio branches: webkitAudioContext suspended with resume + reuse running ctx + Quiz on /test-sistemy-tela/
    let resumed = 0;
    let startedOsc = 0;
    class FakeWebkitAudio {
      constructor() {
        this.state = 'suspended';
        this.currentTime = 0;
        this.destination = {};
      }

      resume() {
        resumed += 1;
        this.state = 'running';
      }

      createOscillator() {
        return {
          type: '',
          frequency: { value: 0 },
          connect() {},
          start() {
            startedOsc += 1;
          },
          stop() {},
        };
      }

      createGain() {
        return {
          gain: {
            setValueAtTime() {},
            exponentialRampToValueAtTime() {},
          },
          connect() {},
        };
      }
    }

    const timerAudio = new MockElement('section', { attrs: { 'data-breath-timer': 'even' } });
    const quizDedicated = new MockElement('section', { attrs: { 'data-body-quiz': '' } });
    resetDomEnv({
      pathname: '/test-sistemy-tela/',
      webkitAudioContext: FakeWebkitAudio,
      elements: [timerAudio, quizDedicated],
    });
    sharedDoc.dispatch('DOMContentLoaded');

    timerAudio.querySelectorAll('.filter-pill')[3].click();
    timerAudio.querySelectorAll('button').find((b) => b.classList.contains('btn-primary')).click();
    assert.equal(resumed, 1);
    assert.equal(startedOsc, 2);

    const dedicatedBars = quizDedicated.querySelectorAll('.filter-bar');
    for (let q = 0; q < 6; q += 1) {
      dedicatedBars[q].children[1].click();
    }
    assert.equal(
      quizDedicated.querySelectorAll('a').some((a) => a.href === '/test-sistemy-tela/'),
      false,
    );

    // 3. AudioContext suspended WITHOUT resume method
    class SuspendedNoResumeAudio extends FakeWebkitAudio {
      constructor() {
        super();
        this.resume = undefined;
      }
    }
    const timerNoResume = new MockElement('section', { attrs: { 'data-breath-timer': 'even' } });
    resetDomEnv({
      AudioContext: SuspendedNoResumeAudio,
      elements: [timerNoResume],
    });
    sharedDoc.dispatch('DOMContentLoaded');
    timerNoResume.querySelectorAll('.filter-pill')[3].click();

    // 4. Throwing AudioContext catch branch
    class ThrowingAudio {
      constructor() {
        throw new Error('audio disabled');
      }
    }
    const timerThrow = new MockElement('section', { attrs: { 'data-breath-timer': 'even' } });
    resetDomEnv({
      AudioContext: ThrowingAudio,
      elements: [timerThrow],
    });
    sharedDoc.dispatch('DOMContentLoaded');
    timerThrow.querySelectorAll('.filter-pill')[3].click();
  });
});
