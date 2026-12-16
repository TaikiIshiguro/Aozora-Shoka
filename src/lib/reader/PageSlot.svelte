<!--
  1ページ分の窓。チャンク全体を段組みした .flow を、
  該当ページ（段）の位置までずらして切り抜いて表示する。
-->
<script lang="ts">
  import type { Geometry } from "./layout";

  let { html, page, geo }: { html: string; page: number; geo: Geometry } = $props();

  let offset = $derived(page * geo.step);
  let transform = $derived(geo.vertical ? `translateY(${-offset}px)` : `translateX(${-offset}px)`);
</script>

<div class="page-slot">
  <div class="flow" style:transform={transform}>
    {@html html}
  </div>
</div>
