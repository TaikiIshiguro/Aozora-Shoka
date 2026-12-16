<!--
  読書画面
  - 縦書き/横書き、全画面組版/書籍風（単ページ・見開き）
  - ページめくり（なし/スライド/めくり）
  - 位置バー、ページ指定、前回位置からの再開（位置は本文の文字オフセットで保存）
-->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import "./reader.css";
  import PageSlot from "./PageSlot.svelte";
  import { computeGeometry } from "./layout";
  import { Paginator, splitChunks } from "./paginate";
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
  type SavedPosition = { offset?: number; chunk?: number; frac?: number };

  const chunks = untrack(() => splitChunks(html));
  /** 各チャンク先頭の、本全体での文字オフセット */
  const chunkBase: number[] = [];
  chunks.forEach((_, i) => chunkBase.push(i === 0 ? 0 : chunkBase[i - 1] + chunks[i - 1].units));

  let settings = $state<ReaderSettings>({ ...DEFAULT_SETTINGS });
  let viewW = $state(0);
  let viewH = $state(0);
  let root: HTMLDivElement;
  let paginator: Paginator | null = null;

  let pages = $state<number[]>(chunks.map(() => 1));
  let allMeasured = $state(false);
  let layingOut = $state(true);
  /** 計測が進んだら描画を更新するための版番号 */
  let version = $state(0);
  let pos = $state<Pos>({ chunk: 0, page: 0 });
  let turn = $state<Turn | null>(null);
  let panelOpen = $state(false);
  let loaded = $state(false);
  /** 次の再レイアウトで移動する位置（本全体の文字オフセット） */
  let pendingOffset: number | null = null;
  let gen = 0;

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

  // 組版に影響する値が変わったらページ分割をやり直す
  const layoutKey = $derived(
    [geo.textW, geo.textH, geo.vertical, settings.fontSize, settings.lineHeight, settings.fontFamily, settings.ruby].join("|"),
  );

  onMount(() => {
    paginator = new Paginator(chunks, root);
    void (async () => {
      const [s, a] = await Promise.all([
        readJson<Partial<ReaderSettings>>("settings"),
        readJson<{ lastPosition?: SavedPosition }>(`annotations/${bookId}`),
      ]);
      if (s) settings = { ...DEFAULT_SETTINGS, ...s };
      const lp = a?.lastPosition;
      if (lp?.offset !== undefined) pendingOffset = lp.offset;
      else if (lp?.chunk !== undefined && chunks[lp.chunk])
        pendingOffset = chunkBase[lp.chunk] + Math.floor((lp.frac ?? 0) * chunks[lp.chunk].units);
      loaded = true;
    })();
    return () => {
      gen++;
      cancelIdleCallback(idleHandle);
      paginator?.destroy();
    };
  });

  let idleHandle = 0;
  let laidOutKey = "";
  $effect(() => {
    const key = layoutKey;
    if (!loaded || !active || viewW === 0 || key === laidOutKey) return;
    laidOutKey = key;
    untrack(relayout);
  });

  /** 現在のページ先頭の、本全体での文字オフセット */
  function currentOffset(): number {
    if (!paginator || layingOut) return pendingOffset ?? 0;
    return chunkBase[pos.chunk] + paginator.pageStart(pos.chunk, pos.page);
  }

  function chunkOfOffset(off: number): number {
    let c = 0;
    while (c + 1 < chunks.length && chunkBase[c + 1] <= off) c++;
    return c;
  }

  function refreshPages() {
    if (!paginator) return;
    pages = chunks.map((_, i) => paginator!.pageCount(i));
    allMeasured = paginator.done.every(Boolean);
    version++;
  }

  async function relayout() {
    if (!paginator) return;
    const target = pendingOffset ?? currentOffset();
    pendingOffset = null;
    finishTurn();
    cancelIdleCallback(idleHandle);
    paginator.reset(geo);
    await seek(target);
  }

  /** 指定オフセットまでページ分割を進めて移動する（長い章では途中で画面更新を挟む） */
  async function seek(target: number) {
    if (!paginator) return;
    const my = ++gen;
    const c = chunkOfOffset(Math.max(0, target));
    const local = Math.min(Math.max(0, target - chunkBase[c]), chunks[c].units - 1);
    layingOut = true;
    let t = performance.now();
    while (!paginator.done[c] && paginator.pageStart(c, Infinity) <= local) {
      paginator.step(c);
      if (performance.now() - t > 40) {
        await new Promise((r) => setTimeout(r));
        if (my !== gen) return;
        t = performance.now();
      }
    }
    pos = { chunk: c, page: alignPage(paginator.pageOf(c, local)) };
    layingOut = false;
    refreshPages();
    scheduleMeasure(my);
  }

  /** 残りのページ分割を空き時間に進める（今の章に近い順） */
  function scheduleMeasure(my: number) {
    idleHandle = requestIdleCallback((deadline) => {
      if (!paginator || my !== gen) return;
      const order = chunks.map((_, i) => i).sort((a, b) => Math.abs(a - pos.chunk) - Math.abs(b - pos.chunk));
      for (const i of order) {
        while (!paginator.done[i] && deadline.timeRemaining() > 6) paginator.step(i);
        if (deadline.timeRemaining() <= 6) break;
      }
      refreshPages();
      if (!allMeasured) scheduleMeasure(my);
    });
  }

  /** そのページが存在するか（必要なら計測して確かめる） */
  function hasPage(c: number, page: number): boolean {
    if (!paginator || layingOut) return false;
    paginator.ensurePage(c, page);
    return page < paginator.starts[c].length;
  }

  function pageHtml(c: number, page: number): string {
    void version;
    return paginator && !layingOut ? paginator.pageHtml(c, page) : "";
  }

  /** 見開きではチャンク（章）の先頭ページを右（横書きは左）に揃える */
  function alignPage(p: number): number {
    return ppv === 2 ? p - (p % 2) : p;
  }

  // 位置の保存
  $effect(() => {
    void pos;
    void version;
    if (!loaded || layingOut) return;
    writeJsonDebounced(`annotations/${bookId}`, { lastPosition: { offset: currentOffset() } });
  });

  $effect(() => {
    if (loaded) writeJsonDebounced("settings", $state.snapshot(settings));
  });

  // ---- ページ移動 ----
  function stepFrom(p: Pos, dir: 1 | -1): Pos | null {
    if (!paginator || layingOut) return null;
    if (dir === 1) {
      if (hasPage(p.chunk, p.page + ppv)) return { chunk: p.chunk, page: p.page + ppv };
      if (p.chunk + 1 < chunks.length) return { chunk: p.chunk + 1, page: 0 };
      return null;
    }
    if (p.page > 0) return { chunk: p.chunk, page: Math.max(0, p.page - ppv) };
    if (p.chunk > 0) {
      const c = p.chunk - 1;
      while (!paginator.done[c]) paginator.step(c);
      refreshPages();
      return { chunk: c, page: alignPage(paginator.starts[c].length - 1) };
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
    if (!paginator || layingOut) return;
    finishTurn();
    g = Math.max(0, Math.min(total - 1, g));
    let c = 0;
    while (c + 1 < chunks.length && offsets[c + 1] <= g) c++;
    const page = g - offsets[c];
    if (page < paginator.starts[c].length) {
      pos = { chunk: c, page: alignPage(page) };
      return;
    }
    // まだ分割していない所: 推定した文字位置へ
    void seek(chunkBase[c] + Math.floor(page * paginator.perPage));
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
    const b: Side = { chunk: p.chunk, page: hasPage(p.chunk, p.page + 1) ? p.page + 1 : null, side: "left" };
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
      <PageSlot html={pageHtml(s.chunk, s.page)} />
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
    {#if layingOut && loaded}
      <p class="laying" role="status">組版しています…</p>
    {/if}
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
  .laying {
    position: absolute;
    z-index: 3;
    margin: 0;
    padding: 8px 16px;
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow-1);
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
