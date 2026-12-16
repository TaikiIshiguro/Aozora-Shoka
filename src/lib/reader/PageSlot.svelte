<!-- 1ページ分の窓。そのページに属する本文だけを描画する -->
<script lang="ts">
  let { html }: { html: string } = $props();
</script>

<div class="page-slot">
  <div class="flow">
    {@html html}
  </div>
</div>
