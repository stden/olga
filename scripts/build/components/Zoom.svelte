<script>
  let { site } = $props();
  const copy = $derived(site.copy.components);
  let zoomInfo = $derived(site.zoomMeetings);
</script>
{#if zoomInfo}<section class="related-box" id="zoom-meetings">
          <p class="section-kicker">{zoomInfo.schedule}</p>
          <h2>{zoomInfo.title}</h2>
          <p class="card-summary">{zoomInfo.summary}</p>
          <ul class="bullet-list">
            {#each zoomInfo.items ?? [] as item, i}{i ? '\n            ' : ''}<li>{item}</li>{/each}
          </ul>
          <div class="detail-actions">
            <a class="btn btn-primary" href="{site.zoomUrl}" target="_blank" rel="noopener noreferrer">{copy.zoomContact}</a>
          </div>
        </section>{/if}
