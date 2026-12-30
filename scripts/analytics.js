function loadAnalytics() {
  if (window.clarity) return;
  window.clarity = (...args) => window.clarity.q.push(args);
  window.clarity.q = [];

  const script = document.createElement('script');
  script.src = 'https://www.clarity.ms/tag/zmgeki9mi6';
  script.async = true;
  script.fetchPriority = 'low';
  document.head.append(script);
}

function scheduleAnalytics() {
  // Give the browser a paint opportunity before starting third-party work.
  window.requestAnimationFrame(() => {
    window.setTimeout(loadAnalytics, 0);
  });
}

if (document.readyState === 'complete') {
  scheduleAnalytics();
} else {
  window.addEventListener('load', scheduleAnalytics, { once: true });
}
