<script>
  let { item, thumbnail = false } = $props();
</script><img class="cover" src={thumbnail ? `/assets/initiation-${item.slug}-384.avif` : item.image} alt={thumbnail ? '' : item.imageAlt} width={thumbnail ? 384 : 960} height={thumbnail ? 256 : 640} loading={thumbnail ? 'lazy' : 'eager'} decoding="async" />
