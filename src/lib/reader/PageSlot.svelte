<!--
  1ページ分の窓。そのページに属する本文だけを描画する。
  base はページ先頭の、本全体での文字オフセット（ハイライト・メモの位置合わせに使う）
-->
<script lang="ts">
  let { html, base }: { html: string; base: number } = $props();
</script>

<div class="page-slot">
  <div class="flow" data-base={base}>
    {@html html}
  </div>
</div>
