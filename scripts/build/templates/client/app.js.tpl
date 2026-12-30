(() => {
  const initApp = () => {
  if (document.querySelector('[data-lazy-media-play], audio[data-src], video[data-src], iframe[data-src]')) {
    import('./scripts/lazy-media.js');
  }
  if (document.querySelector('.site-header')) {
    import('./scripts/holiday.js');
  }


  const searchInput = document.getElementById("catalog-search");
  const clearBtn = document.getElementById("catalog-clear");
  const filterButtons = Array.from(document.querySelectorAll("[data-filter]"));
  const cards = Array.from(document.querySelectorAll(".lesson-card"));
  const controls = document.getElementById("catalog-controls");
  const countEl = document.getElementById("catalog-count");
  const emptyEl = document.getElementById("catalog-empty");
  const toggleAllBtn = document.getElementById("toggle-all");
  const homeSearch = document.getElementById("practice-search");
  const homeSearchInput = document.getElementById("home-search-query");

  if (!cards.length) return;

  const legacyTargets = new Map();
  document.querySelectorAll('[data-legacy-ids]').forEach((target) => {
    target.dataset.legacyIds.split(' ').forEach((id) => legacyTargets.set(id, target));
  });

  let activeFilter = "all";
  let topicPrefix = "";
  let allExpanded = false;
  let filterRaf = 0;

  const cardEntries = cards.map((card) => {
    return {
      el: card,
      category: card.dataset.category || "",
      details: card.querySelector("details"),
    };
  });

  let metadataLoaded = false;
  const syncHashMetadata = async (hash) => {
    if (!hash && !metadataLoaded) return;
    metadataLoaded = true;
    const { updateHashMetadata } = await import('./scripts/section-meta.js');
    if (window.location.hash === hash) updateHashMetadata(hash);
  };

  const pluralizeSections = (count) => {
    const mod10 = count % 10;
    const mod100 = count % 100;
    if (mod10 === 1 && mod100 !== 11) return "{{sectionOne}}";
    if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return "{{sectionFew}}";
    return "{{sectionMany}}";
  };

  const applyFilters = () => {
    const query = (searchInput ? searchInput.value : "").trim().toLowerCase();
    let visibleCount = 0;

    cardEntries.forEach((entry) => {
      const matchesFilter = activeFilter === "all" || entry.category === activeFilter;
      let isVisible = matchesFilter;
      if (isVisible && query) {
        entry.searchableText ??= `${entry.el.dataset.search || ""} ${entry.el.textContent || ""}`.toLowerCase();
        isVisible = entry.searchableText.includes(query);
      }

      entry.el.classList.toggle("is-hidden", !isVisible);
      if (isVisible) visibleCount += 1;
    });

    if (countEl) {
      countEl.textContent = `${topicPrefix}{{shown}} ${visibleCount} {{of}} ${cardEntries.length} ${pluralizeSections(cardEntries.length)}`;
    }
    if (emptyEl) {
      emptyEl.classList.toggle("is-hidden", visibleCount > 0);
    }
    if (clearBtn) {
      clearBtn.classList.toggle("is-hidden", query.length === 0);
    }
  };

  const scheduleFilter = () => {
    if (filterRaf) return;
    filterRaf = window.requestAnimationFrame(() => {
      filterRaf = 0;
      applyFilters();
    });
  };

  const selectFilter = (filter, topic) => {
    activeFilter = filter;
    topicPrefix = topic ? `${topic} · ` : "";
    filterButtons.forEach((btn) => {
      const active = btn.dataset.filter === filter;
      btn.classList.toggle("is-active", active);
      btn.setAttribute("aria-pressed", active ? "true" : "false");
    });
    applyFilters();
  };

  const revealCatalogControls = () => {
    countEl?.focus({ preventScroll: true });
    controls?.scrollIntoView({ block: "start" });
  };

  filterButtons.forEach((btn) => {
    btn.addEventListener("click", () => {
      if (searchInput) searchInput.value = "";
      // The label's text node precedes the decorative arrow.
      const topic = btn.querySelector(".topic-label")?.firstChild.textContent.trim();
      selectFilter(btn.dataset.filter || "all", topic);
      if (btn.classList.contains("topic-card")) {
        if (window.history && typeof window.history.replaceState === "function") {
          window.history.replaceState(null, "", "#catalog");
        }
        syncHashMetadata("#catalog");
        revealCatalogControls();
      }
    });
  });

  if (homeSearch && homeSearchInput && searchInput) {
    homeSearch.addEventListener("submit", (event) => {
      event.preventDefault();
      searchInput.value = homeSearchInput.value;
      selectFilter("all");
      if (window.history && typeof window.history.replaceState === "function") {
        window.history.replaceState(null, "", "#catalog-controls");
      }
      syncHashMetadata("#catalog-controls");
      revealCatalogControls();
    });
  }

  document.querySelectorAll('a[href^="#"]').forEach((link) => {
    link.addEventListener("click", () => {
      if (!link.hash || link.hash.length < 2) {
        syncHashMetadata("#top");
        return;
      }
      syncHashMetadata(link.hash);
      const lesson = document.getElementById(link.hash.slice(1));
      if (!lesson?.classList.contains("lesson-card") || !lesson.classList.contains("is-hidden")) return;
      if (searchInput) searchInput.value = "";
      selectFilter("all");
    });
  });

  if (searchInput) {
    searchInput.addEventListener("input", scheduleFilter);
  }

  if (clearBtn && searchInput) {
    clearBtn.addEventListener("click", () => {
      searchInput.value = "";
      applyFilters();
      searchInput.focus();
    });
  }

  if (toggleAllBtn) {
    toggleAllBtn.addEventListener("click", () => {
      allExpanded = !allExpanded;
      cardEntries.forEach((entry) => {
        if (entry.el.classList.contains("is-hidden")) return;
        if (entry.details) entry.details.open = allExpanded;
      });
      toggleAllBtn.textContent = allExpanded ? "{{collapseAll}}" : "{{expandAll}}";
    });
  }

  const revealTarget = (target) => {
    if (!target.classList.contains("lesson-card")) return false;
    const wasHidden = target.classList.contains("is-hidden");
    if (wasHidden) {
      if (searchInput) searchInput.value = "";
      selectFilter("all");
    }
    const details = target.querySelector("details");
    if (details) details.open = true;
    return wasHidden;
  };

  const revealHashTarget = () => {
    syncHashMetadata(window.location.hash);
    const id = window.location.hash.slice(1);
    const legacy = legacyTargets.get(id);
    const target = legacy || document.getElementById(id);
    if (!target) return;
    if (revealTarget(target) || legacy) target.scrollIntoView({ block: "start" });
  };

  document.addEventListener("click", (event) => {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const link = event.target.closest('a[href^="#"]');
    if (!link || link.target) return;
    const target = document.getElementById(link.hash.slice(1));
    if (target) revealTarget(target);
  });

  window.addEventListener("hashchange", revealHashTarget);
  window.addEventListener("popstate", revealHashTarget);

  applyFilters();
  revealHashTarget();
  };

  initApp();
  window.addEventListener("olga:reinit", initApp);
})();
