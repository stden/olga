<script>
  import Article from './Article.svelte';
  import Course from './Course.svelte';
  import Hub from './Hub.svelte';
  import Material from './Material.svelte';
  import StaticPage from './StaticPage.svelte';

  let { site, page } = $props();
  const copy = $derived(site.copy.components);
  const hubs = ['courses', 'lessons', 'articles', 'initiations', 'practices'];
  const navigation = $derived([['/', copy.home], ...[...hubs, 'about'].map(key =>
    ['/' + key + '/', site.pages[key].breadcrumb])]);

  function current(path) {
    const here = '/' + page.path + '/';
    if (path === here) return 'page';
    if (path !== '/' && here.startsWith(path)) return 'location';
  }
</script>
<body>
  <a class="skip-link" href="#top">{copy.skip}</a>
  <header class="site-header">
    <div class="container header-inner">
      <a class="brand" href="/">
        <svg class="brand-mark" width="48" height="48" viewBox="0 0 48 48" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M24 37c-8-4.5-11.5-12.7 0-26 11.5 13.3 8 21.5 0 26Z"/>
          <path d="M24 37C11 36 7.6 28.9 8.7 18.6c8.4 1.1 13.6 7.5 15.3 18.4ZM24 37c13-1 16.4-8.1 15.3-18.4-8.4 1.1-13.6 7.5-15.3 18.4Z"/>
          <path d="M24 37C13.8 41 7 38.5 3 30.5c4.3-.6 7.4-.1 10.1 1.5M24 37c10.2 4 17 1.5 21-6.5-4.3-.6-7.4-.1-10.1 1.5M24 4v2.4M12 10l1.5 1.7M36 10l-1.5 1.7M24 41.5v2"/>
        </svg>
        <span class="brand-lockup">
          <strong>{site.copy.author.name}</strong>
          <small>{site.catalog.site.heading}</small>
        </span>
      </a>
      <nav class="nav" aria-label={copy.sections}>
        {#each navigation as [path, label], index}{index ? '\n        ' : ''}<a href={path} aria-current={current(path)}>{label}</a>{/each}
      </nav>
      <div class="header-actions">
        <a class="header-search" href="/#practice-search" aria-label={copy.search}>
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" aria-hidden="true">
            <circle cx="10.5" cy="10.5" r="6.5"/>
            <path d="m15.25 15.25 4.5 4.5"/>
          </svg>
        </a>
        <a class="nav-cta" href="/contact/">{site.pages.contact.breadcrumb}</a>
      </div>
    </div>
  </header>

  <main id="top" class="detail-section" tabindex="-1">
    <div class="container">
      <nav class="breadcrumbs" aria-label={copy.breadcrumbs}>
        {#each page.trail as node, i}{#if i} <span aria-hidden="true">/</span> {/if}{#if i === page.trail.length - 1}<span>{node.title}</span>{:else}<a href={new URL(node.url).pathname}>{node.title}</a>{/if}{/each}
      </nav>
      {#if page.kind === 'article'}<Article {site} article={page.view} />{:else if page.kind === 'course'}<Course {site} {page} />{:else if page.blocks}<Material {site} {page} />{:else if hubs.includes(page.kind)}<Hub {site} {page} />{:else}<StaticPage {site} {page} />{/if}
    </div>
  </main>

  <footer class="site-footer">
    <div class="container footer-inner">
      <p><strong>{site.host}</strong> · {copy.footer}</p>
      <p class="footer-meta"><a href="/faq/">{site.pages.faq.breadcrumb}</a> · <a href="/start/">{site.pages.start.breadcrumb}</a> · <a href="/test-sistemy-tela/">{site.pages['test-sistemy-tela'].breadcrumb}</a> · <a href="/contact/">{site.pages.contact.breadcrumb}</a> · <a href="https://tbcest.eu/ru/" target="_blank" rel="noopener">{copy.creator}</a></p>
      <p class="footer-meta">{site.disclaimer}</p>
    </div>
  </footer>
</body>
