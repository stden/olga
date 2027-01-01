(() => {
  const config = window.olgaContactConfig;
  const telegramName = /^[a-z0-9][a-z0-9_]{0,31}$/i;
  const emailAddress = /^[^\s@<>()[\]\\,;:"]+@[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)+$/u;

  if (!config) return;

  const telegram = telegramName.test(config.telegramUsername || "")
    ? new URL(config.telegramUsername, "https://t.me/")
    : null;

  if (telegram) {
    document.querySelectorAll("a[data-contact-telegram]").forEach((link) => {
      link.href = telegram.href;
      link.target = "_blank";
      link.rel = "noopener noreferrer";
    });
  }

  if (config.email && emailAddress.test(config.email)) {
    const encodedEmail = encodeURIComponent(config.email).replace("%40", "@");
    document.querySelectorAll("a[data-contact-email]").forEach((link) => {
      link.href = "mailto:" + encodedEmail;
      link.hidden = false;
    });
  }

  document.querySelectorAll("[data-contact-socials]").forEach((container) => {
    for (const social of config.socialLinks) {
      if (!URL.canParse(social.url)) continue;
      const url = new URL(social.url);
      if (url.protocol !== "https:" || url.username || url.password || !social.label) continue;
      const link = document.createElement("a");
      link.className = "btn btn-secondary";
      link.href = url.href;
      link.target = "_blank";
      link.rel = "noopener noreferrer";
      link.textContent = social.label;
      container.append(link);
    }
    container.hidden = !container.childElementCount;
  });

  const form = document.getElementById("registration-form");
  if (!form || !telegram || !config.programs.length) return;

  const name = form.querySelector("#registration-name");
  const contact = form.querySelector("#registration-contact");
  const program = form.querySelector("#registration-program");
  const message = form.querySelector("#registration-message");
  const consent = form.querySelector("#registration-consent");
  const honeypot = form.querySelector("#registration-website");
  const openDraft = form.querySelector("#registration-open-draft");
  const status = form.querySelector("#registration-status");
  const programTitles = new Map(config.programs.map(({ id, title }) => [id, title]));
  const errors = new Map(
    [name, contact, program, message, consent].map((field) => [
      field,
      document.getElementById(field.getAttribute("aria-describedby")),
    ]),
  );
  let draft = "";

  for (const [id, title] of programTitles) program.add(new Option(title, id));

  function setError(field, warning) {
    const error = errors.get(field);
    error.textContent = warning;
    error.hidden = !warning;
    if (warning) field.setAttribute("aria-invalid", "true");
    else field.removeAttribute("aria-invalid");
  }

  function clearDraft() {
    draft = "";
    openDraft.hidden = true;
    openDraft.disabled = true;
    status.textContent = "";
    status.removeAttribute("data-state");
  }

  form.addEventListener("input", (event) => {
    clearDraft();
    if (errors.has(event.target)) setError(event.target, "");
  });

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    clearDraft();

    if (honeypot.value.trim()) {
      status.textContent = "Не удалось подготовить черновик. Вы можете написать Ольге напрямую в Telegram.";
      status.dataset.state = "error";
      return;
    }

    const nameValue = name.value.trim();
    const contactValue = contact.value.trim();
    const programTitle = programTitles.get(program.value);
    const messageValue = message.value.trim();
    const validContact = emailAddress.test(contactValue)
      || (contactValue.startsWith("@") && telegramName.test(contactValue.slice(1)));
    const warnings = [
      [name, !/\p{L}/u.test(nameValue) || nameValue.length > name.maxLength ? "Укажите имя." : ""],
      [contact, !validContact || contactValue.length > contact.maxLength ? "Укажите email или имя Telegram, начиная с @." : ""],
      [program, programTitle ? "" : "Выберите программу."],
      [message, messageValue.length > message.maxLength ? "Сократите сообщение до 500 символов." : ""],
      [consent, consent.checked ? "" : "Подтвердите согласие на обработку данных."],
    ];

    for (const [field, warning] of warnings) setError(field, warning);
    const firstError = warnings.find(([, warning]) => warning);
    if (firstError) {
      firstError[0].focus();
      return;
    }

    const draftLines = [
      "Здравствуйте, Ольга!",
      "",
      "Я хочу узнать об участии в программе «" + programTitle + "».",
      "Имя: " + nameValue,
      "Контакт для ответа: " + contactValue,
    ];
    if (messageValue) draftLines.push("", messageValue);
    draft = draftLines.join("\n");
    openDraft.hidden = false;
    openDraft.disabled = false;
    status.textContent = "Черновик готов. Откройте Telegram, проверьте текст и отправьте сообщение.";
    status.dataset.state = "success";
    openDraft.focus();
  });

  openDraft.addEventListener("click", () => {
    if (!draft) return;

    // The draft enters a URL only when the visitor explicitly opens Telegram.
    const url = new URL(telegram);
    url.searchParams.set("text", draft);
    const link = document.createElement("a");
    link.href = url.href;
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    link.click();
  });

  form.querySelectorAll("input, select, textarea, button[type='submit']").forEach((field) => {
    field.disabled = false;
  });
  form.hidden = false;
})();
