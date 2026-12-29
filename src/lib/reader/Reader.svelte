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
  import { Paginator, buildToc, chunkText, sliceStart, splitChunks } from "./paginate";
  import { DEFAULT_SETTINGS, paperColors, type ReaderSettings } from "./settings";
  import {
    loadAnnotations,
    newAnnotationId,
    saveAnnotations,
    type Annotations,
    type Highlight,
    type HighlightColor,
  } from "../annotations.svelte";
  import { diffFromDefaults, loadPrefs, prefs, savePrefs } from "../prefs.svelte";
  import { clearOwner, colorLabel, columnLines, domRange, pageFlow, rangeOffsets, setOwnerRanges } from "./annot";
  import AnnotPop from "./AnnotPop.svelte";
  import BookmarkList from "./BookmarkList.svelte";
  import HighlightList from "./HighlightList.svelte";
  import Modal from "../shelf/Modal.svelte";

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
  const totalUnits = chunkBase[chunks.length - 1] + chunks[chunks.length - 1].units;
  /** 同じ本を開いている他のタブと共有する読書データ（しおり・ハイライトもここ） */
  let ann = $state.raw<Annotations | null>(null);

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
  type PanelTab = "toc" | "bookmarks" | "highlights" | "settings";
  let panelTab = $state<PanelTab>("settings");
  /** 「目次・しおり・メモ」で最後に開いた面 */
  let navTab = $state<Exclude<PanelTab, "settings">>("toc");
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
      clearOwner(owner);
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

  /**
   * 移動先として指定された位置（本全体の文字オフセット）。利用者がページをめくるまで保つ。
   * 再レイアウトのたびに見開きの先頭へ揃えた位置を使うと、少しずつ前へずれていくため。
   */
  let anchor: number | null = null;

  /** 現在の読書位置（本全体での文字オフセット） */
  function currentOffset(): number {
    // 組版中（再レイアウトが重なった場合も）は、向かっている位置を返す
    if (!paginator || layingOut) return anchor ?? pendingOffset ?? 0;
    if (anchor !== null) return anchor;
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
    anchor = target;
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
      // 1回の処理は 25ms まで（ページめくりなどの入力を待たせないため）
      const until = performance.now() + Math.min(25, deadline.timeRemaining());
      const left = () => until - performance.now();
      for (const i of order) {
        while (!paginator.done[i] && left() > 6) paginator.step(i);
        if (left() <= 6) break;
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

  /** ページ先頭の、本全体での文字オフセット（描画される切り出しの実際の先頭） */
  function pageBase(c: number, page: number): number {
    void version;
    if (!paginator || layingOut) return 0;
    return chunkBase[c] + sliceStart(chunks[c], paginator.pageStart(c, page));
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
    ann.lastReadAt = Date.now();
    saveAnnotations(bookId, ann);
  });

  // 表示設定: この本の設定は既定値との差分として保存する
  $effect(() => {
    const snap = $state.snapshot(settings) as ReaderSettings;
    if (!loaded || !ann) return;
    // 保存済みの値は購読しない（同じ本を開いた他のタブが別の設定を書くと、互いに書き合って止まらなくなる）
    const a = ann;
    untrack(() => {
      const diff = diffFromDefaults(snap);
      if (JSON.stringify(diff) === JSON.stringify(a.settings ?? {})) return;
      a.settings = diff;
      saveAnnotations(bookId, a);
    });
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

  /** 「目次・しおり・メモ」「表示設定」ボタン: 開いていれば閉じる */
  function togglePanel(kind: "nav" | "settings") {
    const isOpen = panelOpen && (kind === "settings" ? panelTab === "settings" : panelTab !== "settings");
    if (isOpen) panelOpen = false;
    else showPanel(kind === "settings" ? "settings" : navTab);
  }
  function showPanel(tab: PanelTab) {
    panelTab = tab;
    if (tab !== "settings") navTab = tab;
    panelOpen = true;
  }

  // ---- 位置の表示（％・位置バーの印） ----
  function chunkOf(off: number): number {
    return chunkOfOffset(off);
  }
  /** 本全体の文字オフセット → 全体でのページ番号（未計測の章は推定） */
  function globalPageOf(off: number): number {
    void version;
    if (!paginator || layingOut) return 0;
    const c = chunkOf(off);
    const local = off - chunkBase[c];
    const st = paginator.starts[c];
    if (paginator.done[c] || st[st.length - 1] > local) return offsets[c] + paginator.pageOf(c, local);
    return offsets[c] + Math.min(pages[c] - 1, Math.floor(local / paginator.perPage));
  }
  const percentOf = (off: number) => Math.round((off / Math.max(1, totalUnits)) * 1000) / 10;

  /** [from, to) の本文（章をまたいでもよい） */
  function textOf(from: number, to: number, max = Infinity): string {
    let out = "";
    for (let c = chunkOf(from); c < chunks.length && chunkBase[c] < to && out.length < max; c++) {
      const a = Math.max(0, from - chunkBase[c]);
      const b = Math.min(chunks[c].units, to - chunkBase[c]);
      out += (out ? " " : "") + chunkText(chunks[c], a, b, max - out.length);
    }
    return out.length > max ? out.slice(0, max) + "…" : out;
  }

  // ---- しおり ----
  /** 今見ている範囲（見開きなら2ページ分）[開始, 終了) */
  const viewRange = $derived.by((): [number, number] => {
    void version;
    if (!paginator || layingOut) return [0, 0];
    const st = paginator.starts[pos.chunk];
    const last = pos.page + ppv;
    const end = last < st.length ? st[last] : chunks[pos.chunk].units;
    return [chunkBase[pos.chunk] + st[pos.page], chunkBase[pos.chunk] + end];
  });
  const viewBookmarks = $derived(
    (ann?.bookmarks ?? []).filter((b) => b.at.offset >= viewRange[0] && b.at.offset < viewRange[1]),
  );
  let editBookmark = $state<string | null>(null);
  let announce = $state("");
  function say(s: string) {
    announce = "";
    setTimeout(() => (announce = s), 30);
  }

  function toggleBookmark() {
    if (!ann || layingOut) return;
    if (viewBookmarks.length) {
      const ids = new Set(viewBookmarks.map((b) => b.id));
      ann.bookmarks = ann.bookmarks.filter((b) => !ids.has(b.id));
      saveAnnotations(bookId, ann);
      say("しおりを外しました");
      return;
    }
    const at = viewRange[0];
    const name = textOf(at, at + 60, 24) || `${globalPage + 1}ページ`;
    const id = newAnnotationId("bm");
    ann.bookmarks.push({ id, name, at: { offset: at }, createdAt: Date.now() });
    saveAnnotations(bookId, ann);
    say("しおりを挟みました。名前を入力して Enter で決定できます");
    showPanel("bookmarks");
    editBookmark = id;
  }

  function renameBookmark(id: string, name: string) {
    const b = ann?.bookmarks.find((x) => x.id === id);
    if (!b || !ann) return;
    b.name = name;
    b.updatedAt = Date.now();
    saveAnnotations(bookId, ann);
  }
  function deleteBookmark(id: string) {
    if (!ann) return;
    ann.bookmarks = ann.bookmarks.filter((b) => b.id !== id);
    saveAnnotations(bookId, ann);
    say("しおりを削除しました");
  }

  // ---- ハイライト・メモ ----
  const owner = `reader-${Math.random().toString(36).slice(2)}`;
  /** 表示中のハイライトの範囲（クリック判定用） */
  let visibleHl: { id: string; ranges: Range[] }[] = [];
  /** メモの印（.viewport 内の座標） */
  let memoMarks = $state<{ id: string; x: number; y: number; note: string }[]>([]);
  /** 縦書きのハイライトの線（文字の右側。.viewport 内の座標） */
  let hlLines = $state<{ key: string; color: HighlightColor; x: number; y: number; h: number }[]>([]);
  let viewportEl: HTMLDivElement;

  $effect(() => {
    void pos;
    void version;
    void turn;
    void viewW;
    void viewH;
    const hs = ann ? ($state.snapshot(ann.highlights) as Highlight[]) : [];
    const show = active && !layingOut;
    untrack(() => drawHighlights(hs, show));
  });

  function drawHighlights(hs: Highlight[], show: boolean) {
    const byColor = new Map<HighlightColor, Range[]>();
    const vis: typeof visibleHl = [];
    const marks: typeof memoMarks = [];
    const lines: typeof hlLines = [];
    if (show && root) {
      const vp = viewportEl.getBoundingClientRect();
      for (const el of root.querySelectorAll<HTMLElement>(".stage .flow[data-base]")) {
        const pf = pageFlow(el);
        for (const h of hs) {
          const r = domRange(pf, h.range[0].offset, h.range[1].offset);
          if (!r) continue;
          (byColor.get(h.color) ?? byColor.set(h.color, []).get(h.color)!).push(r);
          const v = vis.find((x) => x.id === h.id);
          if (v) v.ranges.push(r);
          else vis.push({ id: h.id, ranges: [r] });
          // 縦書きの線は文字の右側に自前で引く（めくりの最中は描かない）
          if (geo.vertical && !turn) {
            for (const l of columnLines(r)) {
              lines.push({ key: `${h.id}-${lines.length}`, color: h.color, x: l.right - vp.left, y: l.top - vp.top, h: l.bottom - l.top });
            }
          }
          // メモの印は、ハイライトの終わりがこのページにあるとき、その位置に
          if (h.note && !turn && h.range[1].offset <= pf.base + pf.total) {
            const rects = r.getClientRects();
            const last = rects[rects.length - 1];
            if (last) {
              marks.push({
                id: h.id,
                note: h.note,
                x: last.right - vp.left,
                y: (geo.vertical ? last.bottom : last.top) - vp.top,
              });
            }
          }
        }
      }
    }
    visibleHl = vis;
    memoMarks = marks;
    hlLines = lines;
    setOwnerRanges(owner, byColor);
  }

  interface Pop {
    mode: "new" | "edit";
    x: number;
    y: number;
    below: boolean;
    s: number;
    e: number;
    id?: string;
    focus: boolean;
  }
  let pop = $state<Pop | null>(null);
  let popReturn: HTMLElement | null = null;

  /** ミニツールバーの位置（.reader 内の座標）。上に余裕がなければ下に出す */
  function popAt(rect: DOMRect): { x: number; y: number; below: boolean } {
    const r = root.getBoundingClientRect();
    const below = rect.top - r.top < 90;
    const x = Math.max(150, Math.min(r.width - 150, rect.left + rect.width / 2 - r.left));
    return { x, y: (below ? rect.bottom : rect.top) - r.top, below };
  }

  /** 本文の選択が終わったらミニツールバーを出す */
  function onSelectionEnd(byKeyboard = false) {
    const sel = getSelection();
    if (!sel || sel.isCollapsed || !sel.rangeCount) return;
    const range = sel.getRangeAt(0);
    if (!root.querySelector(".stage")?.contains(range.commonAncestorContainer)) return;
    const o = rangeOffsets(range);
    if (!o) return;
    popReturn = byKeyboard ? (document.activeElement as HTMLElement) : null;
    pop = { mode: "new", ...popAt(range.getBoundingClientRect()), s: o[0], e: o[1], focus: byKeyboard };
  }

  $effect(() => {
    const onChange = () => {
      if (pop?.mode === "new" && getSelection()?.isCollapsed) pop = null;
    };
    document.addEventListener("selectionchange", onChange);
    return () => document.removeEventListener("selectionchange", onChange);
  });

  function closePop() {
    pop = null;
    getSelection()?.removeAllRanges();
    if (popReturn?.isConnected) popReturn.focus();
    popReturn = null;
  }

  function openHighlightPop(id: string, rect: DOMRect, focus: boolean) {
    const h = ann?.highlights.find((x) => x.id === id);
    if (!h) return;
    popReturn = focus ? (document.activeElement as HTMLElement) : null;
    pop = { mode: "edit", ...popAt(rect), s: h.range[0].offset, e: h.range[1].offset, id, focus };
  }

  function addHighlight(s: number, e: number, color: HighlightColor, note?: string): string | null {
    if (!ann) return null;
    const h: Highlight = {
      id: newAnnotationId("hl"),
      range: [{ offset: s }, { offset: e }],
      color,
      text: textOf(s, e, 120),
      createdAt: Date.now(),
      ...(note ? { note } : {}),
    };
    ann.highlights.push(h);
    saveAnnotations(bookId, ann);
    return h.id;
  }

  function popColor(c: HighlightColor) {
    if (!pop || !ann) return;
    if (pop.mode === "new") {
      addHighlight(pop.s, pop.e, c);
      say(`${colorLabel(c)}の線を引きました`);
    } else {
      const h = ann.highlights.find((x) => x.id === pop!.id);
      if (h) {
        h.color = c;
        h.updatedAt = Date.now();
      }
      saveAnnotations(bookId, ann);
      say(`${colorLabel(c)}に変えました`);
    }
    closePop();
  }

  async function popCopy() {
    if (!pop) return;
    const text = textOf(pop.s, pop.e);
    try {
      await navigator.clipboard.writeText(text);
      say("コピーしました");
    } catch {
      say("コピーできませんでした");
    }
    closePop();
  }

  function popDelete() {
    if (pop?.id) deleteHighlight(pop.id);
    closePop();
  }

  function deleteHighlight(id: string) {
    if (!ann) return;
    ann.highlights = ann.highlights.filter((h) => h.id !== id);
    saveAnnotations(bookId, ann);
    say("ハイライトを削除しました");
  }

  // メモの編集（新しい選択なら、保存したときに黄色のハイライトとして作る）
  let memo = $state<{ id?: string; s: number; e: number; text: string; excerpt: string } | null>(null);
  let memoReturn = $state.raw<HTMLElement | null>(null);
  function popMemo() {
    if (!pop) return;
    const h = pop.id ? ann?.highlights.find((x) => x.id === pop!.id) : undefined;
    memo = { id: pop.id, s: pop.s, e: pop.e, text: h?.note ?? "", excerpt: textOf(pop.s, pop.e, 80) };
    memoReturn = popReturn;
    pop = null;
  }
  function editMemo(id: string, from: HTMLElement | null) {
    const h = ann?.highlights.find((x) => x.id === id);
    if (!h) return;
    memoReturn = from;
    memo = { id, s: h.range[0].offset, e: h.range[1].offset, text: h.note ?? "", excerpt: h.text ?? textOf(h.range[0].offset, h.range[1].offset, 80) };
  }
  function saveMemo() {
    if (!memo || !ann) return;
    const note = memo.text.trim();
    if (memo.id) {
      const h = ann.highlights.find((x) => x.id === memo!.id);
      if (h) {
        if (note) h.note = note;
        else delete h.note;
        h.updatedAt = Date.now();
      }
      saveAnnotations(bookId, ann);
    } else if (note) {
      addHighlight(memo.s, memo.e, "yellow", note);
    }
    getSelection()?.removeAllRanges();
    say(note ? "メモを保存しました" : "メモを消しました");
    memo = null;
  }

  // ---- 位置バーの印（しおり・ハイライト） ----
  const seekMarks = $derived.by(() => {
    void version;
    if (!ann || total < 2) return [];
    const frac = (off: number) => globalPageOf(off) / (total - 1);
    return [
      ...ann.bookmarks.map((b) => ({ key: b.id, kind: "bm", f: frac(b.at.offset) })),
      ...ann.highlights.map((h) => ({ key: h.id, kind: h.note ? "memo" : "hl", f: frac(h.range[0].offset) })),
    ];
  });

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
    anchor = null;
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
      anchor = null;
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
    if (t instanceof Element && t.closest("input, select, textarea, .panel, .annot-pop, dialog, .memo-mark")) return;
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
    // ハイライトの上なら、そのハイライトの操作を出す
    for (const v of visibleHl) {
      for (const r of v.ranges) {
        for (const rect of r.getClientRects()) {
          if (e.clientX >= rect.left && e.clientX <= rect.right && e.clientY >= rect.top && e.clientY <= rect.bottom) {
            openHighlightPop(v.id, rect, false);
            return;
          }
        }
      }
    }
    if (pop) {
      pop = null;
      return;
    }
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

<svelte:window
  onkeydown={onKey}
  onkeyup={(e) => {
    // キーボード（キャレットブラウズ: F7）で文字を選んだとき
    if (active && e.shiftKey && e.key.startsWith("Arrow")) onSelectionEnd(true);
  }}
/>

{#snippet pageView(s: { chunk: number; page: number | null; side: string })}
  <div class="page {s.side}" class:book={geo.bookStyle}>
    {#if s.page !== null}
      <PageSlot html={pageHtml(s.chunk, s.page)} base={pageBase(s.chunk, s.page)} />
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
    bind:this={viewportEl}
    bind:clientWidth={viewW}
    bind:clientHeight={viewH}
    onclick={onViewportClick}
    onwheel={onWheel}
    onpointerup={() => setTimeout(() => onSelectionEnd())}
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
      {#if viewBookmarks.length && !turn}
        <span class="ribbon" class:left-side={!geo.vertical} aria-hidden="true"></span>
      {/if}
    </div>
    {#each hlLines as l (l.key)}
      <span class="hl-line {l.color}" aria-hidden="true" style:left="{l.x}px" style:top="{l.y}px" style:height="{l.h}px"></span>
    {/each}
    {#each memoMarks as m (m.id)}
      <button
        class="memo-mark"
        style:left="{m.x}px"
        style:top="{m.y}px"
        aria-label="メモ: {m.note}"
        title={m.note}
        onclick={(e) => {
          e.stopPropagation();
          openHighlightPop(m.id, e.currentTarget.getBoundingClientRect(), e.detail === 0);
        }}>✎</button
      >
    {/each}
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
    <div class="seek-wrap">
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
      <!-- しおり・ハイライトの位置の印（位置は一覧パネルで読める） -->
      <div class="seek-marks" aria-hidden="true">
        {#each seekMarks as m (m.key)}
          <span class="mark {m.kind}" style={geo.vertical ? `right:${m.f * 100}%` : `left:${m.f * 100}%`}></span>
        {/each}
      </div>
    </div>
    <button class="btn-icon nav" onclick={() => go(geo.vertical ? -1 : 1)} aria-label={geo.vertical ? "前のページ" : "次のページ"}>▶</button>
    <form class="pageno" onsubmit={submitPage}>
      <label>
        <span class="visually-hidden">ページ番号を指定</span>
        <input type="text" inputmode="numeric" size="4" placeholder={pageLabel} bind:value={pageInput} />
      </label>
      <span aria-live="polite">/ {allMeasured ? "" : "約"}{total}（{Math.round(((globalPage + 1) / total) * 100)}%）</span>
    </form>
    <div class="tools">
      <button class="btn" onclick={toggleBookmark} disabled={!ann || layingOut}>
        {viewBookmarks.length ? "しおりを外す" : "しおりを挟む"}
      </button>
      <button
        class="btn"
        aria-expanded={panelOpen && panelTab !== "settings"}
        aria-controls="reader-panel-{bookId}"
        onclick={() => togglePanel("nav")}
      >
        目次・しおり・メモ
      </button>
      <button class="btn" aria-expanded={panelOpen && panelTab === "settings"} aria-controls="reader-panel-{bookId}" onclick={() => togglePanel("settings")}>
        表示設定
      </button>
      <button class="btn" aria-pressed={fullscreen} onclick={onFullscreen} title="全画面表示（F11）">
        {fullscreen ? "全画面を終了" : "全画面"}
      </button>
    </div>
  </div>

  {#if panelOpen}
    <aside class="panel" id="reader-panel-{bookId}" aria-label={panelTab === "settings" ? "表示設定" : "目次・しおり・メモ"}>
      <div class="panel-head">
        {#if panelTab === "settings"}
          <h2>この本の表示設定</h2>
        {:else}
          <h2 class="visually-hidden">目次・しおり・メモ</h2>
          <div class="ptabs" role="tablist" aria-label="一覧の種類">
            {#each [["toc", "目次"], ["bookmarks", `しおり（${ann?.bookmarks.length ?? 0}）`], ["highlights", `線・メモ（${ann?.highlights.length ?? 0}）`]] as [k, label] (k)}
              <button
                role="tab"
                id="ptab-{bookId}-{k}"
                aria-selected={panelTab === k}
                tabindex={panelTab === k ? 0 : -1}
                onclick={() => showPanel(k as PanelTab)}
                onkeydown={(e) => {
                  const keys = ["toc", "bookmarks", "highlights"] as const;
                  const i = keys.indexOf(panelTab as (typeof keys)[number]);
                  const j = e.key === "ArrowRight" ? (i + 1) % 3 : e.key === "ArrowLeft" ? (i + 2) % 3 : -1;
                  if (j < 0) return;
                  e.preventDefault();
                  showPanel(keys[j]);
                  setTimeout(() => document.getElementById(`ptab-${bookId}-${keys[j]}`)?.focus());
                }}>{label}</button
              >
            {/each}
          </div>
        {/if}
        <button class="btn-icon close" aria-label="閉じる" onclick={() => (panelOpen = false)}>×</button>
      </div>
      {#if panelTab === "bookmarks"}
        <div role="tabpanel" aria-labelledby="ptab-{bookId}-bookmarks">
          <BookmarkList
            bookmarks={ann?.bookmarks ?? []}
            {percentOf}
            bind:editId={editBookmark}
            onJump={(o) => seek(o)}
            onRename={renameBookmark}
            onDelete={deleteBookmark}
          />
        </div>
      {:else if panelTab === "highlights"}
        <div role="tabpanel" aria-labelledby="ptab-{bookId}-highlights">
          <HighlightList
            highlights={ann?.highlights ?? []}
            {percentOf}
            onJump={(o) => seek(o)}
            onMemo={(id) => editMemo(id, document.activeElement as HTMLElement)}
            onDelete={deleteHighlight}
          />
        </div>
      {:else if panelTab === "toc"}
        <div role="tabpanel" aria-labelledby="ptab-{bookId}-toc">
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
        </div>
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

  {#if pop}
    {@const h = pop.id ? ann?.highlights.find((x) => x.id === pop!.id) : undefined}
    <AnnotPop
      x={pop.x}
      y={pop.y}
      below={pop.below}
      mode={pop.mode}
      color={h?.color}
      note={h?.note}
      focus={pop.focus}
      onColor={popColor}
      onMemo={popMemo}
      onCopy={popCopy}
      onDelete={pop.mode === "edit" ? popDelete : undefined}
      onclose={closePop}
    />
  {/if}
  <p class="visually-hidden" aria-live="polite">{announce}</p>
</div>

{#if memo}
  <Modal title={memo.id && memo.text ? "メモを編集" : "メモを付ける"} returnTo={memoReturn} onclose={() => (memo = null)} onsubmit={saveMemo}>
    <blockquote class="memo-quote">{memo.excerpt}</blockquote>
    <label class="memo-field">
      メモ
      <!-- svelte-ignore a11y_autofocus -->
      <textarea bind:value={memo.text} rows="5" maxlength="2000" autofocus></textarea>
    </label>
    {#if !memo.id}<p class="memo-hint">保存すると、選んだ箇所に黄色の線を引いてメモを付けます。</p>{/if}
    {#snippet footer()}
      <button type="button" class="btn" onclick={() => (memo = null)}>キャンセル</button>
      <button type="submit" class="btn btn-primary">保存</button>
    {/snippet}
  </Modal>
{/if}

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
  .seek-wrap {
    position: relative;
    flex: 1;
    min-width: 120px;
    display: flex;
  }
  .seek {
    flex: 1;
    min-width: 0;
    accent-color: var(--color-primary);
  }
  /* 位置バーの印: つまみの可動域（両端 8px 内側）に合わせる */
  .seek-marks {
    position: absolute;
    left: 8px;
    right: 8px;
    top: 0;
    bottom: 0;
    pointer-events: none;
  }
  .seek-marks .mark {
    position: absolute;
    top: 2px;
    width: 3px;
    height: 7px;
    margin-left: -1px;
    border-radius: 1px;
  }
  .seek-marks .mark.bm {
    background: #c0262d;
    height: 9px;
    top: 0;
  }
  .seek-marks .mark.hl {
    background: #a67c00;
    top: auto;
    bottom: 2px;
  }
  .seek-marks .mark.memo {
    background: #0b5fa5;
    top: auto;
    bottom: 2px;
  }
  .ribbon {
    position: absolute;
    top: -4px;
    right: 18%;
    width: 18px;
    height: 64px;
    background: #b3262d;
    clip-path: polygon(0 0, 100% 0, 100% 100%, 50% 82%, 0 100%);
    box-shadow: 0 2px 4px rgb(0 0 0 / 0.3);
    pointer-events: none;
    z-index: 3;
  }
  .ribbon.left-side {
    right: auto;
    left: 18%;
  }
  /* 縦書きのハイライトの線（文字の右側）。色ごとに線の形を変える（横書きは ::highlight の下線） */
  .hl-line {
    position: absolute;
    z-index: 2;
    margin-left: 1px;
    pointer-events: none;
  }
  .hl-line.yellow {
    border-left: 2px solid rgb(166 124 0);
  }
  .hl-line.sky {
    width: 5px;
    border-left: 1.5px solid rgb(11 95 165);
    border-right: 1.5px solid rgb(11 95 165);
  }
  .hl-line.pink {
    width: 5px;
    background: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='5' height='8'%3E%3Cpath d='M2.5 0 Q5 2 2.5 4 Q0 6 2.5 8' fill='none' stroke='%23b02658' stroke-width='1.5'/%3E%3C/svg%3E") repeat-y;
  }
  .hl-line.green {
    border-left: 2.5px dotted rgb(30 110 40);
  }
  .hl-line.orange {
    border-left: 2px dashed rgb(170 80 0);
  }
  .memo-mark {
    position: absolute;
    z-index: 3;
    width: 24px;
    height: 24px;
    margin: -12px 0 0 -4px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 1px solid #0a3d6b;
    border-radius: 50%;
    background: #e6f3fb;
    color: #0a3d6b;
    font-size: 13px;
    line-height: 1;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
  }
  .ptabs {
    display: flex;
    gap: 2px;
    flex-wrap: wrap;
  }
  .ptabs button {
    min-height: 40px;
    padding: 0 10px;
    border: none;
    border-bottom: 3px solid transparent;
    background: none;
    font-size: var(--font-size-sm);
  }
  .ptabs button[aria-selected="true"] {
    border-bottom-color: var(--color-primary);
    font-weight: bold;
    color: var(--color-primary);
  }
  .memo-quote {
    margin: 0;
    padding: 8px 12px;
    border: 1px solid var(--wood-300);
    border-radius: var(--radius);
    background: var(--wood-100);
    word-break: break-all;
  }
  .memo-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-weight: bold;
  }
  .memo-field textarea {
    font: inherit;
    font-weight: normal;
    padding: 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    resize: vertical;
  }
  .memo-hint {
    margin: 0;
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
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
