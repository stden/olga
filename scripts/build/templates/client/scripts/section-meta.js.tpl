const sections = {
    catalog: {
      title: "{{metaCatalogTitle}}",
      description:
        "{{metaCatalogDescription}}",
    },
    "catalog-controls": {
      title: "{{metaControlsTitle}}",
      description:
        "{{metaControlsDescription}}",
    },
    "practice-search": {
      title: "{{metaSearchTitle}}",
      description:
        "{{metaSearchDescription}}",
    },
    initiations: {
      title: "{{metaInitiationsTitle}}",
      description:
        "{{metaInitiationsDescription}}",
    },
    daily: {
      title: "{{metaDailyTitle}}",
      description:
        "{{metaDailyDescription}}",
    },
    format: {
      title: "{{metaFormatTitle}}",
      description:
        "{{metaFormatDescription}}",
    },
    about: {
      title: "{{metaAboutTitle}}",
      description:
        "{{metaAboutDescription}}",
    },
    faq: {
      title: "{{metaFaqTitle}}",
      description:
        "{{metaFaqDescription}}",
    },
    contact: {
      title: "{{metaContactTitle}}",
      description:
        "{{metaContactDescription}}",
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
    section = { title: `${label} — {{metaLessonCourse}}`, description: card.querySelector('.card-summary')?.textContent.trim() };
  }
  applyDocumentMeta(section?.title || baseTitle, section?.description || baseDescription);
}
