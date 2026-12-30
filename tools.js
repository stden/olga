(function () {
  'use strict';

  const BREATH_MODES = {
    even: {
      label: 'Без задержек',
      phases: [
        { name: 'Спокойный вдох', sec: 4 },
        { name: 'Спокойный выдох', sec: 4 },
      ],
    },
    '4-7-8': {
      label: 'Дыхание 4-7-8',
      phases: [
        { name: 'Спокойный вдох носом', sec: 4 },
        { name: 'Мягкая задержка дыхания', sec: 7 },
        { name: 'Плавный длинный выдох', sec: 8 },
      ],
    },
    '4-4-4-4': {
      label: 'Дыхание «по квадрату» 4-4-4-4',
      phases: [
        { name: 'Ровный вдох', sec: 4 },
        { name: 'Спокойная задержка', sec: 4 },
        { name: 'Ровный выдох', sec: 4 },
        { name: 'Пауза в покое', sec: 4 },
      ],
    },
  };

  const QUIZ_QUESTIONS = [
    {
      "prompt": "1. Где сейчас чаще всего ощущается напряжение или «тишина» в теле?",
      "options": [
        {
          "label": "Солнечное сплетение, диафрагма или сжатие в груди",
          "weights": {
            "solar": 3,
            "heart": 1
          }
        },
        {
          "label": "Шея, плечи, поясница или скованность в движении",
          "weights": {
            "fascia": 3,
            "bones": 1
          }
        },
        {
          "label": "Учащённый ритм, поверхностное дыхание, перегрузка",
          "weights": {
            "nervous": 3,
            "mind": 1
          }
        },
        {
          "label": "Тяжесть по утрам, нехватка сил и телесной опоры",
          "weights": {
            "hormones": 2,
            "bones": 2
          }
        }
      ]
    },
    {
      "prompt": "2. Как сейчас ощущаются эмоции и внутренний диалог?",
      "options": [
        {
          "label": "Поток мыслей не утихает, трудно отпустить контроль",
          "weights": {
            "mind": 3,
            "nervous": 1
          }
        },
        {
          "label": "Уязвимость в общении, сложно беречь личные границы",
          "weights": {
            "heart": 3,
            "solar": 1
          }
        },
        {
          "label": "Накопленное раздражение и усталость от волевого усилия",
          "weights": {
            "solar": 2,
            "nervous": 2
          }
        },
        {
          "label": "Спад тонуса, телесная вялость и замедление",
          "weights": {
            "hormones": 3,
            "fascia": 1
          }
        }
      ]
    },
    {
      "prompt": "3. Как тело реагирует на усталость и нагрузку в течение дня?",
      "options": [
        {
          "label": "Вдох остаётся верхним, тело будто постоянно наготове",
          "weights": {
            "nervous": 3,
            "heart": 1
          }
        },
        {
          "label": "Спина, суставы или стопы просят устойчивости и опоры",
          "weights": {
            "bones": 3,
            "fascia": 1
          }
        },
        {
          "label": "Выпадают из внимания отдельные зоны спины, бёдер или стоп",
          "weights": {
            "fascia": 3,
            "solar": 1
          }
        },
        {
          "label": "Ощущается сбой водного ритма, пищеварения или гормонального тонуса",
          "weights": {
            "hormones": 3,
            "bones": 1
          }
        }
      ]
    },
    {
      "prompt": "4. Какое направление программы откликается сильнее всего сейчас?",
      "options": [
        {
          "label": "Переключить нервную систему в спокойное восстановление",
          "weights": {
            "nervous": 2,
            "mind": 2
          }
        },
        {
          "label": "Укрепить центр уверенности и живой энергии",
          "weights": {
            "solar": 3,
            "mind": 1
          }
        },
        {
          "label": "Освободить фасции, осанку и глубокую костную опору",
          "weights": {
            "fascia": 2,
            "bones": 2
          }
        },
        {
          "label": "Раскрыть тепло в груди и честность в отношениях",
          "weights": {
            "heart": 3,
            "mind": 1
          }
        }
      ]
    },
    {
      "prompt": "5. Какой ежедневный шаг проще всего встроить уже сегодня?",
      "options": [
        {
          "label": "3-минутное спокойное дыхание 4-7-8 или 4-4-4-4",
          "weights": {
            "nervous": 2,
            "solar": 2
          }
        },
        {
          "label": "Мягкое движение и внимание к ощущениям в ткани и шаге",
          "weights": {
            "fascia": 2,
            "bones": 2
          }
        },
        {
          "label": "Стакан тёплой воды и щадящий утренний ритм для лимфы",
          "weights": {
            "hormones": 3,
            "fascia": 1
          }
        },
        {
          "label": "Дневник наблюдений без оценки и самокритики",
          "weights": {
            "mind": 3,
            "heart": 1
          }
        }
      ]
    },
    {
      "prompt": "6. Какой главный ориентир хочется поддержать в ближайшую неделю?",
      "options": [
        {
          "label": "Ровный внутренний ритм, тишина и спокойный сон",
          "weights": {
            "nervous": 3
          }
        },
        {
          "label": "Чувство надёжной опоры в позвоночнике и стопах",
          "weights": {
            "bones": 3
          }
        },
        {
          "label": "Ясный ум и живой контакт с собой без автопилота",
          "weights": {
            "mind": 3
          }
        },
        {
          "label": "Тепло в груди, открытое дыхание и энергия в животе",
          "weights": {
            "heart": 2,
            "solar": 1,
            "hormones": 1
          }
        }
      ]
    }
  ];

  const SYSTEM_ORDER = [
    "nervous",
    "solar",
    "fascia",
    "heart",
    "bones",
    "hormones",
    "mind"
  ];

  const QUIZ_RESULTS = {
    "nervous": {
      "label": "Нервная система и баланс восстановления",
      "title": "Главный фокус: Нервная система (симпатика и парасимпатика)",
      "summary": "Сейчас важнее всего мягко снизить фоновую мобилизацию и дать телу сигнал безопасности через длинный выдох и паузы между задачами.",
      "links": [
        {
          "href": "/lessons/nervnaya-sistema/",
          "label": "Урок 10: Нервная система"
        },
        {
          "href": "/initiations/garmonizatsiya-nervnoy-sistemy/",
          "label": "Инициация: Гармонизация нервной системы"
        },
        {
          "href": "/practices/bystryy-vozvrat-v-balans/",
          "label": "Практика 05: Таймер дыхания 4-7-8"
        }
      ]
    },
    "solar": {
      "label": "Солнечное сплетение и энергетические центры",
      "title": "Главный фокус: Солнечное сплетение и центр воли",
      "summary": "Внимание просит область диафрагмы и солнечного сплетения. Мягкое чакровое дыхание и наблюдение без давления возвращают живую энергию.",
      "links": [
        {
          "href": "/lessons/energeticheskie-tsentry/",
          "label": "Урок 3: Энергетические центры"
        },
        {
          "href": "/initiations/chakrovoe-dyhanie-solntse/",
          "label": "Инициация: Чакровое дыхание и «Солнце»"
        },
        {
          "href": "/practices/bystryy-vozvrat-v-balans/",
          "label": "Практика 05: Быстрый возврат в баланс"
        }
      ]
    },
    "fascia": {
      "label": "Фасции и «слепые зоны» тела",
      "title": "Главный фокус: Фасции и «слепые зоны» тела",
      "summary": "Привычные зажимы в плечах, спине и тазу мягко отпускают внимание там, где возвращается микродвижение, тепло и наблюдение без боли.",
      "links": [
        {
          "href": "/lessons/fastsii-i-slepye-zony/",
          "label": "Урок 6: Фасции и «слепые зоны»"
        },
        {
          "href": "/initiations/ustranenie-slepyh-zon/",
          "label": "Инициация: Устранение слепых зон"
        },
        {
          "href": "/practices/dvizhenie-i-naturalnye-tkani/",
          "label": "Практика 03: Движение и ткани"
        }
      ]
    },
    "heart": {
      "label": "Сердце, дыхание и границы в отношениях",
      "title": "Главный фокус: Сердце, дыхание и живой контакт в отношениях",
      "summary": "Область груди и эмоциональных границ просит бережного тепла. Подойдут уроки о сердце и интенсив «Через отношения» с тестом «Река жизни».",
      "links": [
        {
          "href": "/lessons/serdtse-krov-limfa/",
          "label": "Урок 7: Сердце, кровь и лимфа"
        },
        {
          "href": "/courses/cherez-otnosheniya/",
          "label": "Курс «Через отношения» и «Река жизни»"
        },
        {
          "href": "/practices/utro-blagodarnosti/",
          "label": "Практика 01: Утро благодарности"
        }
      ]
    },
    "bones": {
      "label": "Костная система и телесная опора",
      "title": "Главный фокус: Костная система, ось и устойчивость",
      "summary": "Когда не хватает чувства опоры под ногами, помогают практики контакта со стопами, позвоночником и мягкое укрепление глубинного каркаса.",
      "links": [
        {
          "href": "/lessons/kostnaya-sistema/",
          "label": "Урок 8: Костная система"
        },
        {
          "href": "/initiations/napityvanie-kostnoy-sistemy/",
          "label": "Инициация: Напитывание костной системы"
        },
        {
          "href": "/practices/dvizhenie-i-naturalnye-tkani/",
          "label": "Практика 03: Движение"
        }
      ]
    },
    "hormones": {
      "label": "Гормональная система, лимфа и ресурс",
      "title": "Главный фокус: Гормональный фон, лимфа и внутренние органы",
      "summary": "Для восстановления тонуса и мягкого течения лимфы начните с утреннего стакана тёплой воды и урока об эндокринной и органной регуляции.",
      "links": [
        {
          "href": "/lessons/gormonalnaya-sistema/",
          "label": "Урок 9: Гормональная система"
        },
        {
          "href": "/initiations/vklyuchenie-organov/",
          "label": "Инициация: Включение органов"
        },
        {
          "href": "/practices/teplaya-voda-i-limfa/",
          "label": "Практика 02: Вода и лимфа"
        }
      ]
    },
    "mind": {
      "label": "Мозг, сознание и выход из автопилота",
      "title": "Главный фокус: Мозг, сознание и привычки внимания",
      "summary": "Когда много внутреннего шума и самокритики, опору дают короткий дневник наблюдений и мягкое наблюдение за автоматическими программами.",
      "links": [
        {
          "href": "/lessons/mozg-i-soznanie/",
          "label": "Урок 11: Мозг и сознание"
        },
        {
          "href": "/initiations/nastroika-na-resursnost/",
          "label": "Настройка на ресурсность"
        },
        {
          "href": "/practices/dnevnik-nablyudeniy/",
          "label": "Практика 04: Дневник наблюдений"
        }
      ]
    }
  };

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

    const title = el('h2', null, 'Таймер спокойного дыхания');
    const subtitle = el(
      'p',
      'card-summary',
      'Выберите ритм и нажмите «Старт». Дышите без усилия. Если ритм некомфортен, поставьте таймер на паузу и вернитесь к обычному дыханию.',
    );

    const modeBar = el('div', 'filter-bar');
    modeBar.setAttribute('role', 'group');
    modeBar.setAttribute('aria-label', 'Режим дыхания');
    const modeButtons = Object.keys(BREATH_MODES).map(function (key) {
      const button = el('button', 'filter-pill', key === 'even' ? 'Без задержек' : key);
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
    const soundBtn = el('button', 'filter-pill', 'Звуковой сигнал: выкл');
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
    const toggleBtn = el('button', 'btn btn-primary', 'Старт');
    toggleBtn.type = 'button';
    const resetBtn = el('button', 'btn btn-secondary', 'Сбросить');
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
      soundBtn.textContent = state.soundOn ? 'Звуковой сигнал: вкл' : 'Звуковой сигнал: выкл';

      const phaseLabel = mode.label + ' — ' + phase.name;
      if (phaseEl.textContent !== phaseLabel) phaseEl.textContent = phaseLabel;
      countdownEl.textContent = 'Осталось: ' + String(state.remaining) + ' сек.';
      metaEl.textContent = 'Завершено полных циклов: ' + String(state.cycles);
      toggleBtn.textContent = state.running ? 'Пауза' : 'Старт';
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

    const kicker = el('p', 'section-kicker', 'Интерактивная диагностика · 6 вопросов · 7 систем');
    const title = el('h2', null, 'Какая система тела требует внимания прямо сейчас?');
    const subtitle = el(
      'p',
      'card-summary',
      'Отметьте 6 коротких наблюдений о дыхании, телесном отклике и ритме дня — диагностика покажет ведущую систему, урок, инициацию и ежедневную практику.',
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
          'Отвечено: ' + state.answered + ' из ' + QUIZ_QUESTIONS.length + '. Выберите вариант в каждом из шести вопросов.',
        );
        const noteEl = el(
          'p',
          'panel-intro',
          'Информационно-образовательная диагностика по программе курса Ольги Санкара; не является медицинской услугой и не заменяет консультацию врача.',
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
          'Дополнительный фокус: ' + secondary.label + ' — обратите внимание на сочетание этих двух тем в ближайшие дни.',
        ),
      ];

      const breakdownList = el('ul', 'bullet-list');
      for (let r = 0; r < 3; r += 1) {
        const key = ranked[r];
        breakdownList.appendChild(
          el('li', null, (r + 1) + '. ' + QUIZ_RESULTS[key].label + ' — ' + state.scores[key] + ' б.'),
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
        const fullLink = el('a', null, 'Страница теста и 7 систем');
        fullLink.href = '/test-sistemy-tela/';
        linksWrap.appendChild(fullLink);
      }
      nodes.push(linksWrap);

      nodes.push(
        el(
          'p',
          'panel-intro',
          'Подбор носит информационно-образовательный характер, не является медицинской услугой, помогает сориентироваться в материалах курса и не заменяет консультацию врача или психотерапевта.',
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
    const resetBtn = el('button', 'btn btn-secondary', 'Пройти тест заново');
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
