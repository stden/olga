<script>
  let { item, thumbnail = false } = $props();
</script><img class="cover" src={item.image} alt={thumbnail ? '' : item.imageAlt} width="960" height="640" loading={thumbnail ? 'lazy' : 'eager'} decoding="async" />
