(function () {
  'use strict';

  const BREATH_MODES = {
    even: {
      label: '{{evenMode}}',
      phases: [
        { name: '{{evenInhale}}', sec: 4 },
        { name: '{{evenExhale}}', sec: 4 },
      ],
    },
    '4-7-8': {
      label: '{{longMode}}',
      phases: [
        { name: '{{longInhale}}', sec: 4 },
        { name: '{{longPause}}', sec: 7 },
        { name: '{{longExhale}}', sec: 8 },
      ],
    },
    '4-4-4-4': {
      label: '{{squareMode}}',
      phases: [
        { name: '{{squareInhale}}', sec: 4 },
        { name: '{{squareHold}}', sec: 4 },
        { name: '{{squareExhale}}', sec: 4 },
        { name: '{{squarePause}}', sec: 4 },
      ],
    },
  };

  const QUIZ_QUESTIONS = {{@questions}};

  const SYSTEM_ORDER = {{@systemOrder}};

  const QUIZ_RESULTS = {{@results}};

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function playGentleChime(state) {
    if (!state.soundOn) return;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return;
    try {
      if (!state.audioCtx) state.audioCtx = new AudioCtx();
      const ctx = state.audioCtx;
      if (ctx.state === 'suspended' && ctx.resume) ctx.resume();
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.value = 432;
      gain.gain.setValueAtTime(0.001, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.04, ctx.currentTime + 0.03);
      gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.35);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start();
      osc.stop(ctx.currentTime + 0.36);
    } catch {
      // Audio playback can be blocked cleanly without affecting timer functionality
    }
  }

  function initBreathTimer(root) {
    const defaultMode = root.getAttribute('data-breath-timer');
    const state = {
      modeKey: BREATH_MODES[defaultMode] ? defaultMode : 'even',
      running: false,
      phaseIdx: 0,
      remaining: 4,
      cycles: 0,
      soundOn: false,
      timerId: null,
      audioCtx: null,
    };

    const title = el('h2', null, '{{timerTitle}}');
    const subtitle = el(
      'p',
      'card-summary',
      '{{timerIntro}}',
    );

    const modeBar = el('div', 'filter-bar');
    modeBar.setAttribute('role', 'group');
    modeBar.setAttribute('aria-label', '{{timerMode}}');
    const modeButtons = Object.keys(BREATH_MODES).map(function (key) {
      const button = el('button', 'filter-pill', key === 'even' ? '{{evenMode}}' : key);
      button.type = 'button';
      button.addEventListener('click', function () {
        stopInterval();
        state.modeKey = key;
        state.cycles = 0;
        syncResetPhase();
        render();
      });
      modeBar.appendChild(button);
      return { key: key, button: button };
    });
    const soundBtn = el('button', 'filter-pill', '{{soundOff}}');
    soundBtn.type = 'button';
    modeBar.appendChild(soundBtn);

    const readout = el('div', 'related-box');
    const phaseEl = el('h3', null, '');
    phaseEl.setAttribute('aria-live', 'polite');
    const countdownEl = el('p', 'card-summary', '');
    const metaEl = el('p', 'catalog-count', '');
    readout.appendChild(phaseEl);
    readout.appendChild(countdownEl);
    readout.appendChild(metaEl);

    const actions = el('div', 'detail-actions');
    const toggleBtn = el('button', 'btn btn-primary', '{{timerStart}}');
    toggleBtn.type = 'button';
    const resetBtn = el('button', 'btn btn-secondary', '{{timerReset}}');
    resetBtn.type = 'button';
    actions.appendChild(toggleBtn);
    actions.appendChild(resetBtn);

    function syncResetPhase() {
      const mode = BREATH_MODES[state.modeKey];
      state.phaseIdx = 0;
      state.remaining = mode.phases[0].sec;
    }

    function stopInterval() {
      if (state.timerId !== null) {
        window.clearInterval(state.timerId);
        state.timerId = null;
      }
      state.running = false;
    }

    function render() {
      const mode = BREATH_MODES[state.modeKey];
      const phase = mode.phases[state.phaseIdx];
      modeButtons.forEach(function (item) {
        const active = item.key === state.modeKey;
        item.button.classList.toggle('is-active', active);
        item.button.setAttribute('aria-pressed', String(active));
      });
      soundBtn.classList.toggle('is-active', state.soundOn);
      soundBtn.setAttribute('aria-pressed', String(state.soundOn));
      soundBtn.textContent = state.soundOn ? '{{soundOn}}' : '{{soundOff}}';

      const phaseLabel = mode.label + ' — ' + phase.name;
      if (phaseEl.textContent !== phaseLabel) phaseEl.textContent = phaseLabel;
      countdownEl.textContent = '{{timerRemaining}} ' + String(state.remaining) + ' {{timerSeconds}}';
      metaEl.textContent = '{{timerCycles}} ' + String(state.cycles);
      toggleBtn.textContent = state.running ? '{{timerPause}}' : '{{timerStart}}';
    }

    function tick() {
      const mode = BREATH_MODES[state.modeKey];
      if (state.remaining > 1) {
        state.remaining -= 1;
        render();
        return;
      }
      let nextIdx = state.phaseIdx + 1;
      if (nextIdx >= mode.phases.length) {
        nextIdx = 0;
        state.cycles += 1;
      }
      state.phaseIdx = nextIdx;
      state.remaining = mode.phases[nextIdx].sec;
      playGentleChime(state);
      render();
    }

    soundBtn.addEventListener('click', function () {
      state.soundOn = !state.soundOn;
      if (state.soundOn) playGentleChime(state);
      render();
    });

    toggleBtn.addEventListener('click', function () {
      if (state.running) {
        stopInterval();
      } else {
        state.running = true;
        playGentleChime(state);
        state.timerId = window.setInterval(tick, 1000);
      }
      render();
    });

    resetBtn.addEventListener('click', function () {
      stopInterval();
      state.cycles = 0;
      syncResetPhase();
      render();
    });

    syncResetPhase();
    root.replaceChildren(title, subtitle, modeBar, readout, actions);
    render();
  }

  function initBodyQuiz(root) {
    let answers = {};

    const kicker = el('p', 'section-kicker', '{{quizKicker}}');
    const title = el('h2', null, '{{quizTitle}}');
    const subtitle = el(
      'p',
      'card-summary',
      '{{quizIntro}}',
    );
    const questionsWrap = el('div', 'faq-list');
    const resultBox = el('div', 'related-box');
    resultBox.setAttribute('aria-live', 'polite');

    const questionButtons = [];

    function computeScores() {
      const scores = {};
      for (let s = 0; s < SYSTEM_ORDER.length; s += 1) {
        scores[SYSTEM_ORDER[s]] = 0;
      }
      let answered = 0;
      for (let i = 0; i < QUIZ_QUESTIONS.length; i += 1) {
        const optIdx = answers[i];
        if (typeof optIdx === 'number') {
          answered += 1;
          const weights = QUIZ_QUESTIONS[i].options[optIdx].weights;
          const keys = Object.keys(weights);
          for (let k = 0; k < keys.length; k += 1) {
            const key = keys[k];
            scores[key] += weights[key];
          }
        }
      }
      return { answered, scores };
    }

    function renderResult() {
      const state = computeScores();
      if (state.answered < QUIZ_QUESTIONS.length) {
        const progressEl = el(
          'p',
          'card-summary',
          '{{quizAnswered}} ' + state.answered + ' {{of}} ' + QUIZ_QUESTIONS.length + '{{quizInstruction}}',
        );
        const noteEl = el(
          'p',
          'panel-intro',
          '{{quizDisclaimer}}',
        );
        resultBox.replaceChildren(progressEl, noteEl);
        return;
      }

      const ranked = SYSTEM_ORDER.slice().sort(function (a, b) {
        return state.scores[b] - state.scores[a];
      });
      const primaryKey = ranked[0];
      const secondaryKey = ranked[1];
      const primary = QUIZ_RESULTS[primaryKey];
      const secondary = QUIZ_RESULTS[secondaryKey];

      const recHeading = el('h3', null, primary.title);
      const recText = el('p', 'card-summary', primary.summary);
      const nodes = [
        recHeading,
        recText,
        el(
          'p',
          'card-summary',
          '{{quizSecondary}} ' + secondary.label + ' {{quizSecondaryHint}}',
        ),
      ];

      const breakdownList = el('ul', 'bullet-list');
      for (let r = 0; r < 3; r += 1) {
        const key = ranked[r];
        breakdownList.appendChild(
          el('li', null, (r + 1) + '. ' + QUIZ_RESULTS[key].label + ' — ' + state.scores[key] + ' {{quizPoints}}'),
        );
      }
      nodes.push(breakdownList);

      const linksWrap = el('div', 'related-links');
      for (let i = 0; i < primary.links.length; i += 1) {
        const link = el('a', null, primary.links[i].label);
        link.href = primary.links[i].href;
        linksWrap.appendChild(link);
      }
      if (window.location.pathname !== '/test-sistemy-tela/') {
        const fullLink = el('a', null, '{{quizPage}}');
        fullLink.href = '/test-sistemy-tela/';
        linksWrap.appendChild(fullLink);
      }
      nodes.push(linksWrap);

      nodes.push(
        el(
          'p',
          'panel-intro',
          '{{quizSummaryDisclaimer}}',
        ),
      );

      resultBox.replaceChildren.apply(resultBox, nodes);
    }

    for (let qIdx = 0; qIdx < QUIZ_QUESTIONS.length; qIdx += 1) {
      (function (questionIndex) {
        const q = QUIZ_QUESTIONS[questionIndex];
        const block = el('div', 'related-box');
        const promptEl = el('h3', null, q.prompt);
        const bar = el('div', 'filter-bar');
        const btns = [];

        for (let oIdx = 0; oIdx < q.options.length; oIdx += 1) {
          (function (optionIndex) {
            const opt = q.options[optionIndex];
            const btn = el('button', 'filter-pill', opt.label);
            btn.type = 'button';
            btn.setAttribute('aria-pressed', 'false');
            btn.addEventListener('click', function () {
              answers[questionIndex] = optionIndex;
              for (let b = 0; b < btns.length; b += 1) {
                const active = b === optionIndex;
                btns[b].classList.toggle('is-active', active);
                btns[b].setAttribute('aria-pressed', String(active));
              }
              renderResult();
            });
            btns.push(btn);
            bar.appendChild(btn);
          })(oIdx);
        }

        questionButtons.push(btns);
        block.appendChild(promptEl);
        block.appendChild(bar);
        questionsWrap.appendChild(block);
      })(qIdx);
    }

    const resetRow = el('div', 'detail-actions');
    const resetBtn = el('button', 'btn btn-secondary', '{{quizReset}}');
    resetBtn.type = 'button';
    resetBtn.addEventListener('click', function () {
      answers = {};
      for (let i = 0; i < questionButtons.length; i += 1) {
        for (let j = 0; j < questionButtons[i].length; j += 1) {
          questionButtons[i][j].classList.remove('is-active');
          questionButtons[i][j].setAttribute('aria-pressed', 'false');
        }
      }
      renderResult();
    });
    resetRow.appendChild(resetBtn);

    root.replaceChildren(kicker, title, subtitle, questionsWrap, resultBox, resetRow);
    renderResult();
  }

  function initializeTools() {
    const timers = document.querySelectorAll('[data-breath-timer]');
    for (let i = 0; i < timers.length; i += 1) {
      initBreathTimer(timers[i]);
    }
    const quizzes = document.querySelectorAll('[data-body-quiz]');
    for (let j = 0; j < quizzes.length; j += 1) {
      initBodyQuiz(quizzes[j]);
    }
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', initializeTools);
  else initializeTools();
})();
