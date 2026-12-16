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
  import SettingsForm from "./SettingsForm.svelte";
  import { Paginator, buildToc, splitChunks } from "./paginate";
  import { DEFAULT_SETTINGS, paperColors, type ReaderSettings } from "./settings";
  import { loadAnnotations, saveAnnotations, type Annotations } from "../annotations.svelte";
  import { diffFromDefaults, loadPrefs, prefs, savePrefs } from "../prefs.svelte";

  let {
    bookId,
    html,
    active,
    fullscreen = false,
    onFullscreen = () => {},
  }: { bookId: string; html: string; active: boolean; fullscreen?: boolean; onFullscreen?: () => void } = $props();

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
  /** 各チャンク先頭の、本全体での文字オフセット */
  const chunkBase: number[] = [];
  chunks.forEach((_, i) => chunkBase.push(i === 0 ? 0 : chunkBase[i - 1] + chunks[i - 1].units));
  const toc = buildToc(chunks, chunkBase);
  let ann: Annotations | null = null;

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
  let panelTab = $state<"toc" | "settings">("settings");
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
    [geo.textW, geo.textH, geo.vertical, settings.fontSize, settings.lineHeight, settings.fontFamily, settings.ruby, settings.alnum].join("|"),
  );

  onMount(() => {
    paginator = new Paginator(chunks, root);
    void (async () => {
      const [, a] = await Promise.all([loadPrefs(), loadAnnotations(bookId)]);
      ann = a;
      settings = { ...prefs.data.reader, ...(a.settings ?? {}) };
      // フェーズ0 の形式（チャンク番号と割合）にも対応
      const lp = a.lastPosition as { offset?: number; chunk?: number; frac?: number } | undefined;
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

  // 位置の保存（同じ本を複数タブで開いた場合は、最後に操作したタブの位置が残る）
  $effect(() => {
    void pos;
    void version;
    if (!loaded || layingOut || !ann || !active) return;
    const offset = currentOffset();
    if (ann.lastPosition?.offset === offset) return;
    ann.lastPosition = { offset };
    saveAnnotations(bookId, ann);
  });

  // 表示設定: この本の設定は既定値との差分として保存する
  $effect(() => {
    const snap = $state.snapshot(settings) as ReaderSettings;
    if (!loaded || !ann) return;
    const diff = untrack(() => diffFromDefaults(snap));
    if (JSON.stringify(diff) === JSON.stringify(ann.settings ?? {})) return;
    ann.settings = diff;
    saveAnnotations(bookId, ann);
  });

  // 既定値（設定画面）が変わったら、この本で変えていない項目に反映する
  $effect(() => {
    const defaults = JSON.stringify(prefs.data.reader);
    if (!loaded) return;
    untrack(() => {
      const next = { ...JSON.parse(defaults), ...(ann?.settings ?? {}) };
      if (JSON.stringify(next) !== JSON.stringify($state.snapshot(settings))) settings = next;
    });
  });

  function makeDefault() {
    prefs.data.reader = { ...($state.snapshot(settings) as ReaderSettings) };
    savePrefs();
    if (ann) {
      ann.settings = {};
      saveAnnotations(bookId, ann);
    }
  }

  function resetToDefault() {
    if (ann) {
      ann.settings = {};
      saveAnnotations(bookId, ann);
    }
    settings = { ...prefs.data.reader };
  }

  const customized = $derived.by(() => {
    void settings.writing;
    return loaded && Object.keys(diffFromDefaults($state.snapshot(settings) as ReaderSettings)).length > 0;
  });

  // ---- 目次 ----
  const currentTocIndex = $derived.by(() => {
    void pos;
    void version;
    if (layingOut || !paginator) return -1;
    // 今見ているページ（見開きなら2ページ）の終わりまでに始まる見出し
    const last = pos.page + ppv;
    const off =
      chunkBase[pos.chunk] + (last < paginator.starts[pos.chunk].length ? paginator.starts[pos.chunk][last] : chunks[pos.chunk].units) - 1;
    let idx = -1;
    toc.forEach((t, i) => {
      if (t.offset <= off) idx = i;
    });
    return idx;
  });

  function openPanel(tab: "toc" | "settings") {
    if (panelOpen && panelTab === tab) panelOpen = false;
    else {
      panelTab = tab;
      panelOpen = true;
    }
  }

  // ---- 全画面: 下端にカーソルを移動するか、キーボードでフォーカスすると操作部を表示 ----
  let uiVisible = $state(false);
  let hideTimer = 0;
  function showUi() {
    uiVisible = true;
    clearTimeout(hideTimer);
  }
  function scheduleHide() {
    clearTimeout(hideTimer);
    hideTimer = window.setTimeout(() => {
      if (!panelOpen && !root.querySelector(".toolbar:focus-within")) uiVisible = false;
    }, 2000);
  }
  function onPointerMove(e: PointerEvent) {
    if (!fullscreen) return;
    const r = root.getBoundingClientRect();
    if (e.clientY > r.bottom - 48) showUi();
    else if (uiVisible && !panelOpen) scheduleHide();
  }
  $effect(() => {
    if (!fullscreen) uiVisible = false;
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

<!-- svelte-ignore a11y_no_static_element_interactions (全画面時の下端ホバー検出のみ。キーボードでは操作部へのフォーカスで表示) -->
<div
  class="reader"
  class:vertical={geo.vertical}
  class:horizontal={!geo.vertical}
  class:no-ruby={!settings.ruby}
  class:dark={settings.paper === "dark"}
  class:fs={fullscreen}
  class:alnum-tcy={settings.alnum === "tcy"}
  class:alnum-sideways={settings.alnum === "sideways"}
  style={cssVars}
  bind:this={root}
  onpointermove={onPointerMove}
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

  <div
    class="toolbar"
    class:show={uiVisible || panelOpen}
    role="toolbar"
    aria-label="読書操作"
    tabindex="-1"
    onpointerenter={showUi}
    onpointerleave={() => fullscreen && scheduleHide()}
    onfocusin={showUi}
    onfocusout={() => fullscreen && scheduleHide()}
  >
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
    <div class="tools">
      <button class="btn" aria-expanded={panelOpen && panelTab === "toc"} aria-controls="reader-panel-{bookId}" onclick={() => openPanel("toc")}>
        目次
      </button>
      <button class="btn" aria-expanded={panelOpen && panelTab === "settings"} aria-controls="reader-panel-{bookId}" onclick={() => openPanel("settings")}>
        表示設定
      </button>
      <button class="btn" aria-pressed={fullscreen} onclick={onFullscreen} title="全画面表示（F11）">
        {fullscreen ? "全画面を終了" : "全画面"}
      </button>
    </div>
  </div>

  {#if panelOpen}
    <aside class="panel" id="reader-panel-{bookId}" aria-label={panelTab === "toc" ? "目次" : "表示設定"}>
      <div class="panel-head">
        <h2>{panelTab === "toc" ? "目次" : "この本の表示設定"}</h2>
        <button class="btn-icon close" aria-label="閉じる" onclick={() => (panelOpen = false)}>×</button>
      </div>
      {#if panelTab === "toc"}
        {#if toc.length === 0}
          <p class="muted">この本には見出しがありません。</p>
        {:else}
          <ol class="toc">
            {#each toc as t, i (i)}
              <li class="lv{t.level}">
                <button aria-current={i === currentTocIndex ? "location" : undefined} onclick={() => seek(t.offset)}>{t.text}</button>
              </li>
            {/each}
          </ol>
        {/if}
      {:else}
        <SettingsForm bind:settings idPrefix="r-{bookId}" current="{geo.charsPerLine}字×{geo.linesPerPage}行" />
        <div class="scope">
          <p class="muted">{customized ? "この本だけの設定を使っています。" : "既定の設定を使っています。"}</p>
          <button class="btn" onclick={makeDefault} disabled={!customized}>この設定を既定にする</button>
          <button class="btn" onclick={resetToDefault} disabled={!customized}>既定に戻す</button>
        </div>
      {/if}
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
  .tools {
    display: flex;
    gap: 6px;
  }
  /* 全画面: 操作部は画面下端に重ね、普段は隠す */
  .reader.fs {
    grid-template-rows: 1fr;
  }
  .reader.fs .toolbar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 4;
    transform: translateY(100%);
    transition: transform 0.2s ease;
    box-shadow: var(--shadow-2);
  }
  .reader.fs .toolbar.show,
  .reader.fs .toolbar:focus-within {
    transform: none;
  }
  .panel {
    position: absolute;
    right: 12px;
    bottom: 68px;
    z-index: 5;
    width: 340px;
    max-height: calc(100% - 90px);
    overflow: auto;
    padding: 8px 16px 16px;
    background: var(--surface);
    color: var(--ink-base, #1a1a1c);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius);
    box-shadow: var(--shadow-2);
    font-size: var(--font-size-sm);
  }
  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    position: sticky;
    top: -8px;
    background: var(--surface);
    padding-top: 4px;
  }
  .panel h2 {
    font-size: var(--font-size-md);
    margin: 0;
  }
  .panel .close {
    width: var(--hit);
    height: var(--hit);
    font-size: 20px;
  }
  .muted {
    color: var(--ink-muted);
  }
  .scope {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }
  .scope p {
    width: 100%;
    margin: 0;
  }
  .toc {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .toc button {
    width: 100%;
    min-height: 40px;
    text-align: start;
    border: none;
    background: none;
    padding: 4px 8px;
    border-radius: 6px;
  }
  .toc button:hover {
    background: var(--sky-50);
  }
  .toc button[aria-current] {
    background: var(--sky-100);
    font-weight: bold;
  }
  .toc .lv3 button {
    padding-inline-start: 24px;
  }
  .toc .lv4 button {
    padding-inline-start: 40px;
  }
</style>
