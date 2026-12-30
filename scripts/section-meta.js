const sections = {
    catalog: {
      title: "Каталог 14 уроков и практик — Путь к СЕБЕ через ТЕЛО · Ольга Санкара",
      description:
        "Интерактивный каталог 14 уроков курса Ольги Санкара с фильтрами по темам: контакт с собой, энергетические центры, меридианы, фасции, нервная система и ДНК.",
    },
    "catalog-controls": {
      title: "Поиск по урокам и практикам курса — Ольга Санкара",
      description:
        "Быстрый поиск и фильтрация уроков, дыхательных техник, практик для работы с фасциями и квантовых инициаций Ольги Санкара.",
    },
    "practice-search": {
      title: "Поиск телесных и дыхательных практик — Ольга Санкара",
      description:
        "Найдите подходящий урок или практику по вашему запросу: фасции, слепые зоны, дыхание 4-7-8, меридианы, солнечное сплетение, нервная система.",
    },
    initiations: {
      title: "17 квантовых инициаций и настроек — Ольга Санкара",
      description:
        "Полный перечень 12 инициаций по урокам курса и 5 общих энергетических настроек пространства «ПУТЬ к СЕБЕ» Ольги Санкара.",
    },
    daily: {
      title: "5 ежедневных телесных и дыхательных практик — Ольга Санкара",
      description:
        "Ежедневные ритуалы курса Ольги Санкара: утро благодарности, тёплая вода и лимфа, движение, дневник наблюдений и дыхание 4-7-8 с активацией тимуса.",
    },
    format: {
      title: "Формат обучения и живые встречи — курс Ольги Санкара",
      description:
        "Как проходят утренние уроки в записи, вечерние онлайн-эфиры с Ольгой Санкара и бережное сопровождение в закрытом Telegram-чате курса.",
    },
    about: {
      title: "Об авторе курса — Ольга Санкара и методология практик",
      description:
        "История, опыт и бережный подход Ольги Санкара: телесная осознанность, работа с фасциями и дыханием, квантовые инициации и сопровождение.",
    },
    faq: {
      title: "Частые вопросы о курсе и практиках — Ольга Санкара",
      description:
        "Ответы на частые вопросы о курсе «Путь к СЕБЕ Настоящему через ТЕЛО», практиках для работы с фасциями, дыхании 4-7-8, формате и оплате участия.",
    },
    contact: {
      title: "Запись на курс и связь в Telegram (@OljCancara) — Ольга Санкара",
      description:
        "Прямая связь с Ольгой Санкара в Telegram @OljCancara для выбора курса, уточнения условий оплаты и подключения к материалам.",
    },
  };

  const baseTitle = document.title;
  const descMetaEl = document.querySelector('meta[name="description"]');
  const ogTitleEl = document.querySelector('meta[property="og:title"]');
  const ogDescEl = document.querySelector('meta[property="og:description"]');
  const baseDescription = descMetaEl ? descMetaEl.getAttribute("content") || "" : "";

  const applyDocumentMeta = (title, description) => {
    document.title = title;
    if (descMetaEl && description) descMetaEl.setAttribute("content", description);
    if (ogTitleEl) ogTitleEl.setAttribute("content", title);
    if (ogDescEl && description) ogDescEl.setAttribute("content", description);
  };

export function updateHashMetadata(hash) {
  const id = hash.slice(1);
  const card = document.getElementById(id);
  const heading = card?.matches('.lesson-card') && card.querySelector('h3')?.textContent.trim();
  let section = sections[id];
  if (heading) {
    const badge = card.querySelector('.lesson-badge')?.textContent.trim();
    const label = badge ? `${heading} (${badge})` : heading;
    section = { title: `${label} — курс Ольги Санкара`, description: card.querySelector('.card-summary')?.textContent.trim() };
  }
  applyDocumentMeta(section?.title || baseTitle, section?.description || baseDescription);
}
