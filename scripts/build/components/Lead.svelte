<script>
  let { site } = $props();
  const copy = $derived(site.copy.components);
</script>
<a class="btn btn-secondary" data-lead-telegram href={site.guideUrl} target="_blank" rel="noopener noreferrer"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" aria-hidden="true"><path d="m2 11 20-8-4 18-7-6-4-2-5-2Zm5 2L17 7l-6 8"/></svg>{site.authorProfile.telegramBotUrl ? copy.telegramGuide : copy.askGuide}</a>
