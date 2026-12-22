const tools = document.querySelectorAll('[data-body-quiz], [data-breath-timer]');
const load = () => import('/tools.js');
if (tools.length) {
  if ('IntersectionObserver' in window) {
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) {
        observer.disconnect();
        load();
      }
    }, { rootMargin: '400px' });
    tools.forEach(tool => observer.observe(tool));
  } else {
    load();
  }
}
