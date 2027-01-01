<script>
  let { site, home = false } = $props();
  const copy = $derived(site.copy.components);
  let botUrl = $derived(site.authorProfile.telegramBotUrl);
  let label = $derived(botUrl ? copy.getGuide : copy.requestGuide);
  let instructions = $derived(botUrl
    ? copy.guideBotInstruction
    : copy.guideAuthorInstruction);
</script>
<section class="related-box" id="guide">
        <svelte:element this={home ? 'h3' : 'h2'}>{copy.guideTitle}</svelte:element>
        <p class="card-summary">{copy.guideSummary} {instructions}</p>
        <div class="detail-actions">
          <a class="btn btn-primary" href={site.guideUrl} target="_blank" rel="noopener noreferrer">{label}</a>
        </div>
      </section>
