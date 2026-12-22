const initLazyMedia = () => {
    const activateMedia = (el) => {
      if (el.dataset.loaded === "1") return;
      el.dataset.loaded = "1";
      const src = el.dataset.src;
      if (src) {
        el.setAttribute("src", src);
        el.removeAttribute("data-src");
        if (typeof el.load === "function") el.load();
      }
      el.querySelectorAll("source[data-src]").forEach((source) => {
        const s = source.dataset.src;
        if (s) {
          source.setAttribute("src", s);
          source.removeAttribute("data-src");
        }
      });
      if (el.tagName === "AUDIO" || el.tagName === "VIDEO") {
        if (typeof el.load === "function") el.load();
      }
    };

    const deferredEls = Array.from(document.querySelectorAll("audio[data-src], video[data-src], iframe[data-src]"));
    if (deferredEls.length && typeof window.IntersectionObserver === "function") {
      const observer = new window.IntersectionObserver(
        (entries) => {
          entries.forEach((entry) => {
            if (!entry.isIntersecting) return;
            activateMedia(entry.target);
            observer.unobserve(entry.target);
          });
        },
        { rootMargin: "240px 0px" },
      );
      deferredEls.forEach((el) => observer.observe(el));
    }

    document.querySelectorAll("[data-lazy-media]").forEach((facade) => {
      const trigger = facade.querySelector("[data-lazy-media-play]") || facade;
      trigger.addEventListener("click", () => {
        if (facade.dataset.loaded === "1") return;
        facade.dataset.loaded = "1";
        const kind = facade.dataset.mediaKind || "audio";
        const mediaSrc = facade.dataset.mediaSrc || "";
        const mediaTitle = facade.dataset.mediaTitle || "{{mediaTitle}}";
        if (!mediaSrc) return;
        const player = document.createElement(kind === "video" ? "video" : "audio");
        player.controls = true;
        player.preload = "none";
        player.src = mediaSrc;
        player.setAttribute("aria-label", mediaTitle);
        if (kind === "video" && facade.dataset.mediaPoster) {
          player.poster = facade.dataset.mediaPoster;
          player.playsInline = true;
        }
        facade.appendChild(player);
        trigger.classList.add("is-hidden");
        const playPromise = player.play();
        if (playPromise && typeof playPromise.catch === "function") {
          playPromise.catch(() => {});
        }
      });
    });
  };
initLazyMedia();
