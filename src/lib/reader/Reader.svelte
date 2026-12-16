<!--
  読書画面（フェーズ0: 組版エンジンの試作）
  - 縦書き/横書き、全画面組版/書籍風（単ページ・見開き）
  - ページめくり（なし/スライド/めくり）
  - 位置バー、ページ指定、前回位置からの再開
-->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import "./reader.css";
  import PageSlot from "./PageSlot.svelte";
  import { computeGeometry } from "./layout";
  import { Measurer, splitChunks } from "./paginate";
  import { DEFAULT_SETTINGS, PAPERS, paperColors, type ReaderSettings } from "./settings";
  import { readJson, writeJsonDebounced } from "../storage";

  let { bookId, html, active }: { bookId: string; html: string; active: boolean } = $props();

  interface Pos {
    chunk: number;
    page: number;
  }
  interface Turn {
    from: Pos;
    to: Pos;
    dir: 1 | -1;
    kind: "slide" | "curl";
    id: number;
  }

  const chunks = untrack(() => splitChunks(html));

  let settings = $state<ReaderSettings>({ ...DEFAULT_SETTINGS });
  let viewW = $state(0);
  let viewH = $state(0);
  let root: HTMLDivElement;
  let measurer: Measurer | null = null;

  let pages = $state<number[]>(chunks.map(() => 1));
  let measured: boolean[] = chunks.map(() => false);
  let allMeasured = $state(false);
  let pos = $state<Pos>({ chunk: 0, page: 0 });
  let turn = $state<Turn | null>(null);
  let panelOpen = $state(false);
  let loaded = $state(false);
  /** 再レイアウト時に位置を保つための、チャンク内の相対位置 */
  let savedFrac: { chunk: number; frac: number } | null = null;

  const geo = $derived(computeGeometry(Math.max(viewW, 320), Math.max(viewH, 320), settings));
  const ppv = $derived(geo.pagesPerView);
  const offsets = $derived.by(() => {
    const o: number[] = [];
    let sum = 0;
    for (const p of pages) {
      o.push(sum);
      sum += p;
    }
    return o;
  });
  const total = $derived(pages.reduce((a, b) => a + b, 0));
  const globalPage = $derived(offsets[pos.chunk] + pos.page);
  const colors = $derived(paperColors(settings));
  /** 見開きでは「2-3」のように表示 */
  const pageLabel = $derived(
    ppv === 2 && pos.page + 1 < pages[pos.chunk] ? `${globalPage + 1}-${globalPage + 2}` : String(globalPage + 1),
  );
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // 組版に影響する値が変わったら全チャンクを再計測する
  const layoutKey = $derived(
    [
      geo.textW,
      geo.textH,
      geo.vertical,
      settings.fontSize,
      settings.lineHeight,
      settings.fontFamily,
      settings.ruby,
    ].join("|"),
  );

  onMount(() => {
    measurer = new Measurer(root);
    void (async () => {
      const [s, a] = await Promise.all([
        readJson<Partial<ReaderSettings>>("settings"),
        readJson<{ lastPosition?: { chunk: number; frac: number } }>(`annotations/${bookId}`),
      ]);
      if (s) settings = { ...DEFAULT_SETTINGS, ...s };
      if (a?.lastPosition) savedFrac = a.lastPosition;
      loaded = true;
    })();
    return () => measurer?.destroy();
  });

  let idleHandle = 0;
  $effect(() => {
    void layoutKey;
    if (!loaded || !active || viewW === 0) return;
    untrack(relayout);
  });

  function relayout() {
    if (!measurer) return;
    // 現在位置をチャンク内の割合として退避
    const keep = savedFrac ?? { chunk: pos.chunk, frac: pages[pos.chunk] ? pos.page / pages[pos.chunk] : 0 };
    savedFrac = null;
    turn = null;
    measured = chunks.map(() => false);
    allMeasured = false;
    cancelIdleCallback(idleHandle);

    const c = Math.min(keep.chunk, chunks.length - 1);
    const next = [...pages];
    next[c] = measurer.pages(chunks[c], geo);
    measured[c] = true;
    // 未計測チャンクは、計測済みチャンクの1ページ当たり文字数から推定
    const perPage = Math.max(1, chunks[c].chars / next[c]);
    for (let i = 0; i < chunks.length; i++) {
      if (!measured[i]) next[i] = Math.max(1, Math.ceil(chunks[i].chars / perPage));
    }
    pages = next;
    pos = { chunk: c, page: alignPage(Math.min(next[c] - 1, Math.floor(keep.frac * next[c]))) };
    scheduleMeasure();
  }

  function scheduleMeasure() {
    idleHandle = requestIdleCallback((deadline) => {
      if (!measurer) return;
      const next = [...pages];
      let changed = false;
      for (let i = 0; i < chunks.length; i++) {
        if (measured[i]) continue;
        if (deadline.timeRemaining() < 4) break;
        next[i] = measurer.pages(chunks[i], geo);
        measured[i] = true;
        changed = true;
      }
      if (changed) pages = next;
      if (measured.every(Boolean)) allMeasured = true;
      else scheduleMeasure();
    });
  }

  function ensureMeasured(c: number) {
    if (measured[c] || !measurer) return;
    const n = measurer.pages(chunks[c], geo);
    measured[c] = true;
    if (n !== pages[c]) pages = pages.map((p, i) => (i === c ? n : p));
  }

  /** 見開きではチャンク（章）の先頭ページを右（横書きは左）に揃える */
  function alignPage(p: number): number {
    return ppv === 2 ? p - (p % 2) : p;
  }

  // 位置の保存（文字オフセット化はフェーズ2で実装）
  $effect(() => {
    if (!loaded || !allMeasured) return;
    const frac = pos.page / pages[pos.chunk];
    writeJsonDebounced(`annotations/${bookId}`, { lastPosition: { chunk: pos.chunk, frac } });
  });

  $effect(() => {
    if (loaded) writeJsonDebounced("settings", $state.snapshot(settings));
  });

  // ---- ページ移動 ----
  function stepFrom(p: Pos, dir: 1 | -1): Pos | null {
    if (dir === 1) {
      if (p.page + ppv < pages[p.chunk]) return { chunk: p.chunk, page: p.page + ppv };
      if (p.chunk + 1 < chunks.length) {
        ensureMeasured(p.chunk + 1);
        return { chunk: p.chunk + 1, page: 0 };
      }
      return null;
    }
    if (p.page > 0) return { chunk: p.chunk, page: Math.max(0, p.page - ppv) };
    if (p.chunk > 0) {
      ensureMeasured(p.chunk - 1);
      return { chunk: p.chunk - 1, page: alignPage(pages[p.chunk - 1] - 1) };
    }
    return null;
  }

  let turnTimer = 0;
  let turnSeq = 0;
  /** 古いアニメーションの終了で新しいめくりを片付けないよう id で照合 */
  function endTurn(id: number) {
    if (turn?.id === id) finishTurn();
  }
  function go(dir: 1 | -1) {
    if (turn) finishTurn();
    const to = stepFrom(pos, dir);
    if (!to) return;
    const noAnim = reducedMotion || settings.animation === "none" || (!geo.bookStyle && settings.animation === "curl");
    const kind = noAnim ? null : (settings.animation as Turn["kind"]);
    if (kind) {
      turn = { from: pos, to, dir, kind, id: ++turnSeq };
      // 通常はアニメーション終了で片付ける。こちらは取りこぼし対策
      turnTimer = window.setTimeout(finishTurn, 2000);
    }
    pos = to;
  }

  function finishTurn() {
    clearTimeout(turnTimer);
    turn = null;
  }

  function goToGlobal(g: number) {
    finishTurn();
    g = Math.max(0, Math.min(total - 1, g));
    let c = 0;
    while (c + 1 < chunks.length && offsets[c + 1] <= g) c++;
    ensureMeasured(c);
    pos = { chunk: c, page: alignPage(Math.min(pages[c] - 1, g - offsets[c])) };
  }

  // ---- 表示するページの組（左から右の順） ----
  interface Side {
    chunk: number;
    page: number | null; // null = 白紙
    side: "left" | "right" | "single";
  }
  function sidesOf(p: Pos): Side[] {
    if (ppv === 1) return [{ chunk: p.chunk, page: p.page, side: "single" }];
    const a: Side = { chunk: p.chunk, page: p.page, side: "right" };
    const b: Side = { chunk: p.chunk, page: p.page + 1 < pages[p.chunk] ? p.page + 1 : null, side: "left" };
    // 縦書きは右から読む（若い頁が右）、横書きは左から読む
    if (geo.vertical) return [b, a];
    a.side = "left";
    b.side = "right";
    return [a, b];
  }

  /** めくり効果: 動く紙（leaf）の配置と表裏 */
  const curl = $derived.by(() => {
    if (!turn || turn.kind !== "curl") return null;
    const { from, to, dir, id } = turn;
    const forwardLeft = geo.vertical; // 縦書きは左へ読み進む
    if (ppv === 1) {
      // 単ページ: 進むときは今のページが綴じ側を軸に去り、戻るときは前のページが戻ってくる
      const pivotRight = geo.vertical;
      const sign = pivotRight ? 1 : -1;
      return dir === 1
        ? { id, under: sidesOf(to), front: sidesOf(from)[0], back: null, leafLeft: 0, pivotRight, from: 0, to: 180 * sign }
        : { id, under: sidesOf(from), front: sidesOf(to)[0], back: null, leafLeft: 0, pivotRight, from: 180 * sign, to: 0 };
    }
    // 見開き: めくられる側 S（進むときは読み進む側、戻るときは反対側）
    const sIsLeft = dir === 1 ? forwardLeft : !forwardLeft;
    const oldSides = sidesOf(from);
    const newSides = sidesOf(to);
    const si = sIsLeft ? 0 : 1;
    const oi = 1 - si;
    const under = [0, 1].map((i) => (i === si ? newSides[i] : oldSides[i]));
    return {
      id,
      under,
      front: oldSides[si],
      back: newSides[oi],
      leafLeft: sIsLeft ? 0 : geo.pageW,
      pivotRight: sIsLeft,
      from: 0,
      to: sIsLeft ? 180 : -180,
    };
  });

  function flip(node: HTMLElement, params: { from: number; to: number; id: number }) {
    node.animate(
      [{ transform: `rotateY(${params.from}deg)` }, { transform: `rotateY(${params.to}deg)` }],
      { duration: 500, easing: "cubic-bezier(.45,.05,.35,1)", fill: "forwards" },
    ).finished.then(() => endTurn(params.id), () => {});
  }

  function slide(node: HTMLElement, params: { out: boolean; toLeft: boolean; id: number }) {
    const d = params.toLeft ? -1 : 1;
    const frames = params.out
      ? [{ transform: "translateX(0)", opacity: 1 }, { transform: `translateX(${d * 40}%)`, opacity: 0 }]
      : [{ transform: `translateX(${-d * 40}%)`, opacity: 0 }, { transform: "translateX(0)", opacity: 1 }];
    const anim = node.animate(frames, { duration: 260, easing: "ease-out", fill: "forwards" });
    if (!params.out) anim.finished.then(() => endTurn(params.id), () => {});
  }

  // ---- 入力 ----
  function onKey(e: KeyboardEvent) {
    if (!active) return;
    const t = e.target;
    if (t instanceof Element && t.closest("input, select, textarea, .panel")) return;
    const fwdKey = geo.vertical ? "ArrowLeft" : "ArrowRight";
    const backKey = geo.vertical ? "ArrowRight" : "ArrowLeft";
    if (e.key === fwdKey || e.key === "PageDown" || (e.key === " " && !e.shiftKey)) go(1);
    else if (e.key === backKey || e.key === "PageUp" || (e.key === " " && e.shiftKey)) go(-1);
    else if (e.key === "Home") goToGlobal(0);
    else if (e.key === "End") goToGlobal(total - 1);
    else return;
    e.preventDefault();
  }

  function onViewportClick(e: MouseEvent) {
    if (window.getSelection()?.toString()) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const x = (e.clientX - rect.left) / rect.width;
    const leftZone = x < 0.35;
    const rightZone = x > 0.65;
    if (!leftZone && !rightZone) return;
    const forward = geo.vertical ? leftZone : rightZone;
    go(forward ? 1 : -1);
  }

  let wheelLock = 0;
  function onWheel(e: WheelEvent) {
    if (Math.abs(e.deltaY) < 4 || performance.now() < wheelLock) return;
    wheelLock = performance.now() + 220;
    go(e.deltaY > 0 ? 1 : -1);
  }

  let pageInput = $state("");
  function submitPage(e: SubmitEvent) {
    e.preventDefault();
    const n = parseInt(pageInput, 10);
    if (!Number.isNaN(n)) goToGlobal(n - 1);
    pageInput = "";
  }

  const cssVars = $derived(
    [
      `--fs:${settings.fontSize}px`,
      `--lh:${settings.lineHeight}`,
      `--font:${settings.fontFamily}`,
      `--text-w:${geo.textW}px`,
      `--text-h:${geo.textH}px`,
      `--pad:${geo.pad}px`,
      `--page-w:${geo.pageW}px`,
      `--page-h:${geo.pageH}px`,
      `--paper:${colors.bg}`,
      `--ink:${colors.ink}`,
    ].join(";"),
  );
</script>

<svelte:window onkeydown={onKey} />

{#snippet pageView(s: { chunk: number; page: number | null; side: string })}
  <div class="page {s.side}" class:book={geo.bookStyle}>
    {#if s.page !== null}
      <PageSlot html={chunks[s.chunk].html} page={s.page} {geo} />
    {/if}
  </div>
{/snippet}

{#snippet spreadView(p: Pos)}
  {#each sidesOf(p) as s (s.side)}
    {@render pageView(s)}
  {/each}
{/snippet}

<div
  class="reader"
  class:vertical={geo.vertical}
  class:horizontal={!geo.vertical}
  class:no-ruby={!settings.ruby}
  class:dark={settings.paper === "dark"}
  style={cssVars}
  bind:this={root}
>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (キーボード操作は window で受ける) -->
  <div
    class="viewport"
    bind:clientWidth={viewW}
    bind:clientHeight={viewH}
    onclick={onViewportClick}
    onwheel={onWheel}
  >
    <div class="stage" style:width="{geo.pageW * ppv}px" style:height="{geo.pageH}px">
      {#if curl}
        <div class="layer">
          {#each curl.under as s (s.side)}{@render pageView(s)}{/each}
        </div>
        <div
          class="leaf"
          class:pivot-right={curl.pivotRight}
          style:left="{curl.leafLeft}px"
          use:flip={{ from: curl.from, to: curl.to, id: curl.id }}
        >
          <div class="face front">{@render pageView(curl.front)}</div>
          <div class="face back">
            {#if curl.back}{@render pageView(curl.back)}{:else}<div class="page book"></div>{/if}
          </div>
        </div>
      {:else if turn && turn.kind === "slide"}
        {@const toLeft = geo.vertical ? turn.dir === -1 : turn.dir === 1}
        <div class="layer" use:slide={{ out: true, toLeft, id: turn.id }}>{@render spreadView(turn.from)}</div>
        <div class="layer" use:slide={{ out: false, toLeft, id: turn.id }}>{@render spreadView(turn.to)}</div>
      {:else}
        <div class="layer">{@render spreadView(pos)}</div>
      {/if}
    </div>
  </div>

  <div class="toolbar" role="toolbar" aria-label="読書操作">
    <button class="btn-icon nav" onclick={() => go(geo.vertical ? 1 : -1)} aria-label={geo.vertical ? "次のページ" : "前のページ"}>◀</button>
    <input
      class="seek"
      type="range"
      min="1"
      max={total}
      value={globalPage + 1}
      dir={geo.vertical ? "rtl" : "ltr"}
      aria-label="全体の位置"
      aria-valuetext="{globalPage + 1} / {total} ページ"
      oninput={(e) => goToGlobal(Number(e.currentTarget.value) - 1)}
    />
    <button class="btn-icon nav" onclick={() => go(geo.vertical ? -1 : 1)} aria-label={geo.vertical ? "前のページ" : "次のページ"}>▶</button>
    <form class="pageno" onsubmit={submitPage}>
      <label>
        <span class="visually-hidden">ページ番号を指定</span>
        <input type="text" inputmode="numeric" size="4" placeholder={pageLabel} bind:value={pageInput} />
      </label>
      <span aria-live="polite">/ {allMeasured ? "" : "約"}{total}（{Math.round(((globalPage + 1) / total) * 100)}%）</span>
    </form>
    <button class="btn" aria-expanded={panelOpen} aria-controls="reader-panel-{bookId}" onclick={() => (panelOpen = !panelOpen)}>
      表示設定
    </button>
  </div>

  {#if panelOpen}
    <aside class="panel" id="reader-panel-{bookId}" aria-label="表示設定">
      <fieldset>
        <legend>読む向き</legend>
        <label><input type="radio" bind:group={settings.writing} value="vertical" /> 縦書き</label>
        <label><input type="radio" bind:group={settings.writing} value="horizontal" /> 横書き</label>
      </fieldset>
      <fieldset>
        <legend>ページ設定</legend>
        <label><input type="radio" bind:group={settings.pageMode} value="full" /> 全画面に文字表示</label>
        <label><input type="radio" bind:group={settings.pageMode} value="single" /> 書籍風（単ページ）</label>
        <label><input type="radio" bind:group={settings.pageMode} value="spread" /> 書籍風（見開き）</label>
      </fieldset>
      <fieldset>
        <legend>ページめくり効果</legend>
        <label><input type="radio" bind:group={settings.animation} value="none" /> なし</label>
        <label><input type="radio" bind:group={settings.animation} value="slide" /> スライド</label>
        <label><input type="radio" bind:group={settings.animation} value="curl" /> めくり（書籍風のみ）</label>
      </fieldset>
      <label class="range">
        文字サイズ {settings.fontSize}px
        <input type="range" min="12" max="40" step="1" bind:value={settings.fontSize} />
      </label>
      <label class="range">
        行間 {settings.lineHeight.toFixed(1)}
        <input type="range" min="1.4" max="2.4" step="0.1" bind:value={settings.lineHeight} />
      </label>
      <label class="range">
        一行の文字数 {settings.charsPerLine === 0 ? "自動" : `${settings.charsPerLine}字`}（現在 {geo.charsPerLine}字×{geo.linesPerPage}行）
        <input type="range" min="0" max="60" step="1" bind:value={settings.charsPerLine} />
      </label>
      <label class="check"><input type="checkbox" bind:checked={settings.ruby} /> 振り仮名を表示</label>
      <fieldset>
        <legend>紙の色</legend>
        {#each Object.entries(PAPERS) as [key, p] (key)}
          <label><input type="radio" bind:group={settings.paper} value={key} /> {p.label}</label>
        {/each}
        <label><input type="radio" bind:group={settings.paper} value="custom" /> 任意の色</label>
        {#if settings.paper === "custom"}
          <label>紙 <input type="color" bind:value={settings.customPaper} /></label>
          <label>文字 <input type="color" bind:value={settings.customInk} /></label>
        {/if}
      </fieldset>
    </aside>
  {/if}
</div>

<style>
  .reader {
    position: relative;
    display: grid;
    grid-template-rows: 1fr auto;
    height: 100%;
    background: var(--reader-bg, #e9e4da);
  }
  .reader.dark {
    --reader-bg: #121314;
  }
  .viewport {
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
    user-select: text;
  }
  .stage {
    position: relative;
    perspective: 2400px;
  }
  .layer {
    position: absolute;
    inset: 0;
    display: flex;
  }
  .page {
    position: relative;
    display: grid;
    place-items: center;
    width: var(--page-w);
    height: var(--page-h);
    background: var(--paper);
  }
  /* 書籍風: 紙の影とノド（綴じ側）の陰影 */
  .page.book {
    box-shadow: 0 2px 10px rgb(0 0 0 / 0.25);
  }
  .page.book.left::after,
  .page.book.right::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    width: 12%;
    pointer-events: none;
  }
  .page.book.left::after {
    right: 0;
    background: linear-gradient(to left, rgb(0 0 0 / 0.16), transparent);
  }
  .page.book.right::after {
    left: 0;
    background: linear-gradient(to right, rgb(0 0 0 / 0.16), transparent);
  }
  .leaf {
    position: absolute;
    top: 0;
    width: var(--page-w);
    height: var(--page-h);
    transform-style: preserve-3d;
    transform-origin: 0 50%;
    z-index: 2;
  }
  .leaf.pivot-right {
    transform-origin: 100% 50%;
  }
  .face {
    position: absolute;
    inset: 0;
    backface-visibility: hidden;
  }
  .face.back {
    transform: rotateY(180deg);
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 16px;
    background: var(--surface);
    border-top: 1px solid var(--line-soft);
  }
  .nav {
    width: var(--hit);
    height: var(--hit);
    color: var(--color-primary);
  }
  .seek {
    flex: 1;
    min-width: 120px;
    accent-color: var(--color-primary);
  }
  .pageno {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--font-size-sm);
    white-space: nowrap;
  }
  .pageno input {
    min-height: 36px;
    width: 5em;
    text-align: end;
    font: inherit;
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 0 6px;
  }
  .panel {
    position: absolute;
    right: 12px;
    bottom: 68px;
    width: 320px;
    max-height: calc(100% - 90px);
    overflow: auto;
    padding: 12px 16px;
    background: var(--surface);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius);
    box-shadow: var(--shadow-2);
    font-size: var(--font-size-sm);
    display: grid;
    gap: 10px;
  }
  .panel fieldset {
    border: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
  }
  .panel legend {
    font-weight: bold;
    margin-bottom: 2px;
  }
  .panel label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 32px;
  }
  .panel .range {
    display: grid;
  }
  .panel input[type="range"] {
    width: 100%;
    accent-color: var(--color-primary);
  }
</style>
