<script>
  let { site, link = false } = $props();
  const copy = $derived(site.copy.components);
</script>
<section class="panel" id="breath-timer" data-breath-timer="even">
        <h2>{copy.timerTitle}</h2>
        <p class="card-summary">{copy.timerIntro}</p>{#if link}
        <p class="card-page-link"><a href="/test-sistemy-tela/">{copy.takeQuiz}</a></p>{/if}
      </section>
