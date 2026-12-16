<!--
  書架画面（仕様書 4.4）。左に本棚の一覧、右に選択中の本棚。
  並べ替えはポインタ操作で自前実装している（Tauri のファイルドロップを有効にしていると
  Windows では HTML5 のドラッグ&ドロップが働かないため）。
-->
<script lang="ts">
  import { tick } from "svelte";
  import { downloadWork, importPaths, onImportProgress, pickFiles, type ImportProgress } from "../api";
  import {
    addBooks,
    addShelf,
    addTag,
    bookColors,
    currentShelf,
    deleteShelf,
    library,
    moveItem,
    moveShelf,
    rebindBook,
    removeBook,
    removeTag,
    renameShelf,
    selectShelf,
    setFaceOut,
    updateTag,
    workIdOf,
    type ShelfItem,
    type TagItem,
  } from "../library.svelte";
  import type { DataInfo } from "../storage";
  import ColorDialog from "./ColorDialog.svelte";
  import ContextMenu, { type MenuEntry } from "./ContextMenu.svelte";
  import ItemFace from "./ItemFace.svelte";
  import Modal from "./Modal.svelte";
  import TagDialog from "./TagDialog.svelte";

  let {
    onOpen,
    onSearch,
    onDeleted,
    info,
  }: {
    onOpen: (bookId: string, newTab: boolean) => void;
    onSearch: () => void;
    onDeleted: (bookId: string) => void;
    info: DataInfo | null;
  } = $props();

  const shelf = $derived(currentShelf());
  const bookCount = (items: ShelfItem[]) => items.filter((i) => i.kind === "book").length;

  /* ---- 取り込み ---- */

  let message = $state("");
  let errors = $state<{ path: string; error: string }[]>([]);
  let progress = $state<ImportProgress | null>(null);

  export async function importFrom(paths: string[]) {
    if (!paths.length) return;
    message = "取り込んでいます…";
    errors = [];
    const off = await onImportProgress((p) => (progress = p));
    try {
      const r = await importPaths(paths);
      const metas = r.results.flatMap((x) => (x.meta ? [x.meta] : []));
      addBooks(metas);
      errors = r.results.flatMap((x) => (x.error ? [{ path: x.path, error: x.error }] : []));
      message = `${metas.length}冊を「${shelf.name}」に取り込みました${errors.length ? `（${errors.length}件は失敗）` : ""}${r.catalog ? "。作品リストも取り込みました" : ""}`;
    } catch (e) {
      message = String(e);
    } finally {
      off();
      progress = null;
    }
  }

  async function pick(folder: boolean) {
    try {
      await importFrom(await pickFiles(folder));
    } catch (e) {
      message = String(e);
    }
  }

  /* ---- 棚内の簡易検索 ---- */

  let query = $state("");
  // 作品リストの検索キーと同じ正規化（全角→半角・小文字・カタカナ→ひらがな・空白と「・」を除く）
  const fold = (s: string) =>
    s
      .normalize("NFKC")
      .toLowerCase()
      .replace(/[\s・]/g, "")
      .replace(/[ァ-ヶ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0x60));
  const q = $derived(fold(query.trim()));
  function matches(item: ShelfItem): boolean {
    if (!q) return true;
    if (item.kind === "tag") return fold(item.text).includes(q);
    const b = library.data.books[item.bookId];
    return !!b && (fold(b.title).includes(q) || fold(b.author).includes(q) || !!b.yomi?.includes(q));
  }
  const hitCount = $derived(q ? shelf.items.filter((i) => i.kind === "book" && matches(i)).length : 0);

  /* ---- 読み上げ（並べ替えの結果など） ---- */

  let announce = $state("");
  function say(s: string) {
    announce = "";
    tick().then(() => (announce = s));
  }
  const nameOf = (item: ShelfItem) => (item.kind === "tag" ? `札「${item.text}」` : `「${library.data.books[item.bookId]?.title ?? ""}」`);

  /* ---- キーボード操作（ロービングタブインデックス） ---- */

  let listEl: HTMLUListElement | undefined = $state();
  let focusIndex = $state(0);
  $effect(() => {
    if (focusIndex >= shelf.items.length) focusIndex = Math.max(0, shelf.items.length - 1);
  });

  const itemEls = () => (listEl ? [...listEl.querySelectorAll<HTMLElement>(":scope > li")] : []);

  async function focusItem(i: number) {
    focusIndex = i;
    await tick();
    itemEls()[i]?.querySelector<HTMLElement>("button")?.focus();
  }

  /** 上下の段で、横位置が最も近い項目の番号 */
  function verticalNeighbor(i: number, dir: 1 | -1): number | null {
    const els = itemEls();
    const r = els[i]?.getBoundingClientRect();
    if (!r) return null;
    const cx = r.left + r.width / 2;
    let best: number | null = null;
    let bestRowTop = dir > 0 ? Infinity : -Infinity;
    let bestDx = Infinity;
    els.forEach((el, j) => {
      const s = el.getBoundingClientRect();
      const otherRow = dir > 0 ? s.top > r.bottom - 1 : s.bottom < r.top + 1;
      if (!otherRow) return;
      const closerRow = dir > 0 ? s.top < bestRowTop - 1 : s.top > bestRowTop + 1;
      const sameRow = Math.abs(s.top - bestRowTop) <= 1;
      const dx = Math.abs(s.left + s.width / 2 - cx);
      if (closerRow || (sameRow && dx < bestDx)) {
        best = j;
        bestRowTop = s.top;
        bestDx = dx;
      }
    });
    return best;
  }

  function moveTo(i: number, final: number) {
    const n = shelf.items.length;
    final = Math.max(0, Math.min(n - 1, final));
    if (final === i) return;
    const item = shelf.items[i];
    const at = moveItem(shelf.id, i, shelf.id, final > i ? final + 1 : final);
    say(`${nameOf(item)}を${at + 1}番目に移動しました`);
    focusItem(at);
  }

  function onItemKey(e: KeyboardEvent, i: number) {
    const n = shelf.items.length;
    const move = e.ctrlKey || e.metaKey;
    let target: number | null = null;
    switch (e.key) {
      case "ArrowRight":
        target = i + 1;
        break;
      case "ArrowLeft":
        target = i - 1;
        break;
      case "ArrowDown":
        target = verticalNeighbor(i, 1);
        break;
      case "ArrowUp":
        target = verticalNeighbor(i, -1);
        break;
      case "Home":
        target = 0;
        break;
      case "End":
        target = n - 1;
        break;
      case "ContextMenu":
        e.preventDefault();
        openItemMenu(i, e.currentTarget as HTMLElement);
        return;
      case "F10":
        if (e.shiftKey) {
          e.preventDefault();
          openItemMenu(i, e.currentTarget as HTMLElement);
        }
        return;
      default:
        return;
    }
    e.preventDefault();
    if (target === null || target < 0 || target >= n) return;
    if (move) moveTo(i, target);
    else focusItem(target);
  }

  /* ---- ドラッグ&ドロップ ---- */

  interface Drag {
    index: number;
    item: ShelfItem;
    ghost: HTMLElement;
    offX: number;
    offY: number;
    x: number;
    y: number;
    /** 落とし先: 本棚と、並べ替え前の配列での挿入位置 */
    target: { shelf: string; at: number } | null;
    marker: { left: number; top: number; height: number } | null;
  }

  let drag = $state<Drag | null>(null);
  let press: { index: number; x: number; y: number; el: HTMLElement; id: number } | null = null;
  let suppressClick = false;
  let scroller: HTMLElement | undefined = $state();
  let ghostLayer: HTMLElement | undefined = $state();
  let raf = 0;
  const BOARD = 18; // 棚板の厚さ（CSS の --board と同じ）

  function onPointerDown(e: PointerEvent, i: number) {
    if (e.button !== 0 || drag) return;
    press = { index: i, x: e.clientX, y: e.clientY, el: e.currentTarget as HTMLElement, id: e.pointerId };
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", cancelDrag);
  }

  function startDrag(e: PointerEvent) {
    if (!press || !ghostLayer) return;
    const r = press.el.getBoundingClientRect();
    const ghost = press.el.cloneNode(true) as HTMLElement;
    ghost.removeAttribute("id");
    ghost.style.width = `${r.width}px`;
    ghost.style.height = `${r.height}px`;
    ghostLayer.appendChild(ghost);
    drag = {
      index: press.index,
      item: shelf.items[press.index],
      ghost,
      offX: press.x - r.left,
      offY: press.y - r.top,
      x: e.clientX,
      y: e.clientY,
      target: null,
      marker: null,
    };
    window.addEventListener("keydown", onDragKey, true);
    raf = requestAnimationFrame(autoScroll);
  }

  function onPointerMove(e: PointerEvent) {
    if (!press) return;
    if (!drag) {
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < 6) return;
      startDrag(e);
      if (!drag) return;
    }
    drag.x = e.clientX;
    drag.y = e.clientY;
    updateTarget();
  }

  function updateTarget() {
    if (!drag || !listEl) return;
    const { x, y } = drag;
    drag.ghost.style.transform = `translate(${x - drag.offX}px, ${y - drag.offY}px)`;
    const hit = document.elementFromPoint(x, y);
    const side = hit?.closest<HTMLElement>("[data-drop-shelf]");
    if (side) {
      const id = side.dataset.dropShelf!;
      drag.target = id === shelf.id ? null : { shelf: id, at: Infinity };
      drag.marker = null;
      return;
    }
    if (!scroller?.contains(hit)) {
      drag.target = null;
      drag.marker = null;
      return;
    }
    const els = itemEls();
    const base = listEl.getBoundingClientRect();
    const rel = (r: DOMRect) => ({ left: r.left - base.left, top: r.top - base.top, height: r.height });
    // 指している段（項目の上端〜棚板の下端）
    const row = els.map((el, i) => ({ i, r: el.getBoundingClientRect() })).filter(({ r }) => y >= r.top - 14 && y <= r.bottom + BOARD);
    let at: number;
    let marker: Drag["marker"];
    if (!els.length) {
      at = 0;
      marker = { left: 16, top: 14, height: 180 };
    } else if (!row.length) {
      const first = els[0].getBoundingClientRect();
      if (y < first.top) {
        at = 0;
        marker = { ...rel(first), left: rel(first).left - 3 };
      } else {
        at = els.length;
        const last = els[els.length - 1].getBoundingClientRect();
        marker = { ...rel(last), left: rel(last).left + last.width + 1 };
      }
    } else {
      const before = row.find(({ r }) => x < r.left + r.width / 2);
      if (before) {
        at = before.i;
        marker = { ...rel(before.r), left: rel(before.r).left - 3 };
      } else {
        const last = row[row.length - 1];
        at = last.i + 1;
        marker = { ...rel(last.r), left: rel(last.r).left + last.r.width + 1 };
      }
    }
    const noop = at === drag.index || at === drag.index + 1;
    drag.target = noop ? null : { shelf: shelf.id, at };
    drag.marker = noop ? null : marker;
  }

  /** 端に近づけたら本棚を自動でスクロールする */
  function autoScroll() {
    if (!drag || !scroller) return;
    const r = scroller.getBoundingClientRect();
    const edge = 48;
    let dy = 0;
    if (drag.y < r.top + edge && drag.y > r.top - edge) dy = -Math.ceil((r.top + edge - drag.y) / 4);
    else if (drag.y > r.bottom - edge && drag.y < r.bottom + edge) dy = Math.ceil((drag.y - (r.bottom - edge)) / 4);
    if (dy) {
      scroller.scrollTop += dy;
      updateTarget();
    }
    raf = requestAnimationFrame(autoScroll);
  }

  function endListeners() {
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", cancelDrag);
    window.removeEventListener("keydown", onDragKey, true);
    cancelAnimationFrame(raf);
  }

  function onPointerUp() {
    endListeners();
    press = null;
    if (!drag) return;
    const d = drag;
    d.ghost.remove();
    drag = null;
    suppressClick = true;
    setTimeout(() => (suppressClick = false));
    if (!d.target) return;
    const toName = library.data.shelves.find((s) => s.id === d.target!.shelf)?.name ?? "";
    const at = moveItem(shelf.id, d.index, d.target.shelf, d.target.at);
    if (d.target.shelf === shelf.id) {
      say(`${nameOf(d.item)}を${at + 1}番目に移動しました`);
      focusIndex = at;
    } else {
      say(`${nameOf(d.item)}を「${toName}」へ移動しました`);
    }
  }

  function cancelDrag() {
    endListeners();
    press = null;
    if (drag) {
      drag.ghost.remove();
      drag = null;
      suppressClick = true;
      setTimeout(() => (suppressClick = false));
    }
  }

  function onDragKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      cancelDrag();
      say("移動を取り消しました");
    }
  }

  function onItemClick(item: ShelfItem, i: number, el: HTMLElement) {
    if (suppressClick) return;
    focusIndex = i;
    if (item.kind === "book") {
      if (library.missing[item.bookId]) void fetchMissing(item.bookId);
      else onOpen(item.bookId, false);
    } else openTagDialog(item, el);
  }

  /* ---- 本文が手元に無い本（別の端末から読み込んだ書架など） ---- */
  let downloading = $state<Record<string, true>>({});
  async function fetchMissing(bookId: string) {
    const title = library.data.books[bookId]?.title ?? "";
    const workId = workIdOf(bookId);
    if (!workId) {
      message = `「${title}」の本文はこの端末にありません。元のファイルから取り込み直してください。`;
      return;
    }
    if (downloading[bookId]) return;
    downloading[bookId] = true;
    message = `「${title}」をダウンロードしています…`;
    try {
      const meta = await downloadWork(workId);
      rebindBook(bookId, meta);
      message = `「${title}」をダウンロードしました`;
      say(message);
    } catch (e) {
      const err = String(e);
      message = err.includes("作品リスト")
        ? `「${title}」をダウンロードするには、先に「作品を探す」で作品リストを取得してください。`
        : `「${title}」をダウンロードできませんでした: ${err}`;
    } finally {
      delete downloading[bookId];
    }
  }

  /* ---- メニューとダイアログ ---- */

  let menu = $state<{ x: number; y: number; label: string; items: MenuEntry[]; returnTo: HTMLElement | null } | null>(null);

  type DialogState =
    | { type: "colors"; bookId: string }
    | { type: "tag"; tag?: TagItem; at: number }
    | { type: "move"; index: number }
    | { type: "info"; bookId: string }
    | { type: "deleteBook"; bookId: string }
    | { type: "newShelf" }
    | { type: "renameShelf"; shelfId: string }
    | { type: "deleteShelf"; shelfId: string };
  let dialog = $state<DialogState | null>(null);
  let returnTo = $state.raw<HTMLElement | null>(null);
  let field = $state("");
  let dest = $state("");

  function openDialog(d: DialogState, from: HTMLElement | null) {
    returnTo = from;
    field = "";
    dest = "";
    if (d.type === "renameShelf") field = library.data.shelves.find((s) => s.id === d.shelfId)?.name ?? "";
    if (d.type === "move" || d.type === "deleteShelf") {
      const exclude = d.type === "move" ? shelf.id : d.shelfId;
      dest = library.data.shelves.find((s) => s.id !== exclude)?.id ?? "";
    }
    dialog = d;
  }
  const closeDialog = () => (dialog = null);

  function openTagDialog(tag: TagItem | undefined, from: HTMLElement | null, at = shelf.items.length) {
    openDialog({ type: "tag", tag, at }, from);
  }

  function showMenu(e: MouseEvent | null, anchor: HTMLElement, label: string, items: MenuEntry[]) {
    const r = anchor.getBoundingClientRect();
    menu = { x: e ? e.clientX : r.right - 8, y: e ? e.clientY : r.top + 16, label, items, returnTo: anchor };
  }

  function openItemMenu(i: number, el: HTMLElement, e: MouseEvent | null = null) {
    const item = shelf.items[i];
    focusIndex = i;
    const btn = el.closest("li")?.querySelector<HTMLElement>("button") ?? el;
    const multi = library.data.shelves.length > 1;
    if (item.kind === "tag") {
      showMenu(e, btn, `札「${item.text}」のメニュー`, [
        { label: "札を編集…", onselect: () => openTagDialog(item, btn) },
        { label: "別の本棚へ移動…", disabled: !multi, onselect: () => openDialog({ type: "move", index: i }, btn) },
        "sep",
        {
          label: "札を削除",
          danger: true,
          onselect: () => {
            removeTag(item.id);
            say(`札「${item.text}」を削除しました`);
            focusItem(Math.min(i, shelf.items.length - 1));
          },
        },
      ]);
      return;
    }
    const b = library.data.books[item.bookId];
    const missing = !!library.missing[item.bookId];
    showMenu(e, btn, `「${b?.title}」のメニュー`, [
      ...(missing
        ? [{ label: "本文をダウンロード", onselect: () => void fetchMissing(item.bookId) }]
        : [
            { label: "読む", onselect: () => onOpen(item.bookId, false) },
            { label: "新しいタブで読む", onselect: () => onOpen(item.bookId, true) },
          ]),
      "sep",
      {
        label: item.faceOut ? "背表紙に戻す" : "面陳にする（表紙を見せる）",
        onselect: () => {
          setFaceOut(item.bookId, !item.faceOut);
          focusItem(i);
        },
      },
      { label: "色を設定…", onselect: () => openDialog({ type: "colors", bookId: item.bookId }, btn) },
      { label: "別の本棚へ移動…", disabled: !multi, onselect: () => openDialog({ type: "move", index: i }, btn) },
      { label: "札をこの後ろに追加…", onselect: () => openTagDialog(undefined, btn, i + 1) },
      { label: "書誌情報", onselect: () => openDialog({ type: "info", bookId: item.bookId }, btn) },
      "sep",
      { label: "削除…", danger: true, onselect: () => openDialog({ type: "deleteBook", bookId: item.bookId }, btn) },
    ]);
  }

  function openShelfMenu(id: string, anchor: HTMLElement, e: MouseEvent | null = null) {
    const i = library.data.shelves.findIndex((s) => s.id === id);
    const n = library.data.shelves.length;
    const s = library.data.shelves[i];
    showMenu(e, anchor, `本棚「${s.name}」のメニュー`, [
      { label: "名前を変更…", onselect: () => openDialog({ type: "renameShelf", shelfId: id }, anchor) },
      { label: "上へ移動", disabled: i === 0, onselect: () => (moveShelf(id, -1), say(`「${s.name}」を上へ移動しました`)) },
      { label: "下へ移動", disabled: i === n - 1, onselect: () => (moveShelf(id, 1), say(`「${s.name}」を下へ移動しました`)) },
      "sep",
      { label: "本棚を削除…", danger: true, disabled: n < 2, onselect: () => openDialog({ type: "deleteShelf", shelfId: id }, anchor) },
    ]);
  }

  function onCaseContext(e: MouseEvent) {
    if ((e.target as HTMLElement).closest("li")) return;
    e.preventDefault();
    showMenu(e, e.currentTarget as HTMLElement, "本棚のメニュー", [
      { label: "札を追加…", onselect: () => openTagDialog(undefined, null) },
    ]);
  }

  async function confirmDeleteBook(bookId: string) {
    const title = library.data.books[bookId]?.title ?? "";
    const i = shelf.items.findIndex((x) => x.kind === "book" && x.bookId === bookId);
    closeDialog();
    onDeleted(bookId);
    try {
      await removeBook(bookId);
      say(`「${title}」を削除しました`);
      message = `「${title}」を削除しました`;
    } catch (e) {
      message = String(e);
    }
    if (i >= 0 && shelf.items.length) focusItem(Math.min(i, shelf.items.length - 1));
  }

  function submitMove(index: number) {
    if (!dest) return;
    const item = shelf.items[index];
    const name = library.data.shelves.find((s) => s.id === dest)?.name ?? "";
    moveItem(shelf.id, index, dest, Infinity);
    closeDialog();
    say(`${nameOf(item)}を「${name}」へ移動しました`);
    if (shelf.items.length) focusItem(Math.min(index, shelf.items.length - 1));
  }

  function dateText(ms: number) {
    return ms ? new Date(ms).toLocaleString("ja-JP") : "—";
  }
</script>

<section class="root" aria-label="書架">
  <aside class="sidebar" aria-labelledby="shelves-h">
    <h2 id="shelves-h">本棚</h2>
    <ul class="shelf-list">
      {#each library.data.shelves as s (s.id)}
        <li class:current={s.id === shelf.id} class:drop={drag?.target?.shelf === s.id && s.id !== shelf.id}>
          <button
            class="shelf-btn"
            data-drop-shelf={s.id}
            aria-current={s.id === shelf.id ? "true" : undefined}
            onclick={() => selectShelf(s.id)}
            oncontextmenu={(e) => {
              e.preventDefault();
              openShelfMenu(s.id, e.currentTarget, e);
            }}
          >
            <span class="shelf-name">{s.name}</span>
            <span class="count">{bookCount(s.items)}冊</span>
          </button>
          <button class="btn-icon more" aria-label="本棚「{s.name}」のメニュー" aria-haspopup="menu" onclick={(e) => openShelfMenu(s.id, e.currentTarget)}>⋯</button>
        </li>
      {/each}
    </ul>
    <button class="btn add-shelf" onclick={(e) => openDialog({ type: "newShelf" }, e.currentTarget)}>＋ 本棚を追加</button>
    {#if info}
      <p class="info">
        データ保存先:<br /><code>{info.root}</code>
        {#if !info.writable}
          <br /><strong class="error" role="alert">
            このフォルダに書き込めません（{info.error}）。EXE を書き込み可能な場所（デスクトップやドキュメントなど）へ移動してください。
          </strong>
        {/if}
      </p>
    {/if}
  </aside>

  <div class="main">
    <header>
      <div class="title-row">
        <h1>{shelf.name}<span class="sub">{bookCount(shelf.items)}冊</span></h1>
        <label class="find">
          <span class="visually-hidden">この本棚の中を探す</span>
          <input type="search" placeholder="棚の中を探す（題名・著者）" bind:value={query} />
        </label>
      </div>
      <div class="actions">
        <button class="btn btn-primary" onclick={onSearch}>作品を探す</button>
        <button class="btn" onclick={() => pick(false)}>ファイルから取り込む</button>
        <button class="btn" onclick={() => pick(true)}>フォルダから取り込む</button>
        <button class="btn" onclick={(e) => openTagDialog(undefined, e.currentTarget)}>札を追加</button>
      </div>
      <div aria-live="polite" class="status">
        {#if progress}
          <p>取り込み中: {progress.done} / {progress.total} {progress.name}</p>
          <progress max={progress.total} value={progress.done}></progress>
        {:else if message}
          <p>{message}</p>
        {/if}
        {#if q}<p>{hitCount}冊が一致しました（一致しない本は薄く表示しています）</p>{/if}
      </div>
      {#if errors.length}
        <details class="errors">
          <summary>失敗したファイル（{errors.length}件）</summary>
          <ul>
            {#each errors as e (e.path)}<li><code>{e.path}</code>: {e.error}</li>{/each}
          </ul>
        </details>
      {/if}
    </header>

    <div class="scroller" bind:this={scroller}>
      <p id="shelf-help" class="help">
        本を押すと読めます。ドラッグで並べ替え、左の本棚へドロップで移動できます。キーボードでは矢印キーで選び、Ctrl＋矢印で移動、Shift＋F10 でメニューを開きます。
      </p>
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul class="case" class:dragging={!!drag} bind:this={listEl} aria-label="本棚「{shelf.name}」" aria-describedby="shelf-help" oncontextmenu={onCaseContext}>
        {#each shelf.items as item, i (item.kind === "book" ? item.bookId : item.id)}
          {@const b = item.kind === "book" ? library.data.books[item.bookId] : null}
          <li
            class:dim={!matches(item)}
            class:lifted={drag?.index === i}
            class:missing={item.kind === "book" && library.missing[item.bookId]}
            aria-busy={item.kind === "book" && downloading[item.bookId] ? "true" : undefined}
          >
            {#if item.kind === "book" && b}
              {@const c = bookColors(b)}
              <button
                class="item"
                tabindex={i === focusIndex ? 0 : -1}
                aria-label="{b.title}　{b.author}（{b.charCount.toLocaleString()}字）{item.faceOut ? '　面陳' : ''}{library.missing[item.bookId]
                  ? '　未取得（押すとダウンロード）'
                  : ''}"
                title="{b.title} / {b.author}"
                onpointerdown={(e) => onPointerDown(e, i)}
                onclick={(e) => onItemClick(item, i, e.currentTarget)}
                onkeydown={(e) => onItemKey(e, i)}
                onfocus={() => (focusIndex = i)}
                oncontextmenu={(e) => {
                  e.preventDefault();
                  openItemMenu(i, e.currentTarget, e);
                }}
              >
                {#if item.faceOut}
                  <ItemFace kind="cover" title={b.title} author={b.author} cover={c.cover} ink={c.title} />
                {:else}
                  <ItemFace kind="spine" title={b.title} chars={b.charCount} cover={c.cover} ink={c.title} />
                {/if}
              </button>
            {:else if item.kind === "tag"}
              <button
                class="item"
                tabindex={i === focusIndex ? 0 : -1}
                aria-label="札: {item.text}"
                onpointerdown={(e) => onPointerDown(e, i)}
                onclick={(e) => onItemClick(item, i, e.currentTarget)}
                onkeydown={(e) => onItemKey(e, i)}
                onfocus={() => (focusIndex = i)}
                oncontextmenu={(e) => {
                  e.preventDefault();
                  openItemMenu(i, e.currentTarget, e);
                }}
              >
                <ItemFace kind="tag" text={item.text} color={item.color} style={item.style} />
              </button>
            {/if}
          </li>
        {/each}
        {#if drag?.marker}
          <span class="marker" aria-hidden="true" style:left="{drag.marker.left}px" style:top="{drag.marker.top}px" style:height="{drag.marker.height}px"></span>
        {/if}
      </ul>
      {#if !shelf.items.length}
        <p class="empty">
          この本棚にはまだ本がありません。「作品を探す」から青空文庫の作品を取り込むか、zip・txt・html ファイルやフォルダをウィンドウにドラッグ&ドロップしてください。
        </p>
      {/if}
    </div>
  </div>

  <div class="ghosts" bind:this={ghostLayer} aria-hidden="true"></div>
  <p class="visually-hidden" aria-live="assertive">{announce}</p>
</section>

{#if menu}
  <ContextMenu {...menu} onclose={() => (menu = null)} />
{/if}

{#if dialog?.type === "colors" && library.data.books[dialog.bookId]}
  <ColorDialog book={library.data.books[dialog.bookId]} {returnTo} onclose={closeDialog} />
{:else if dialog?.type === "tag"}
  {@const d = dialog}
  <TagDialog
    tag={d.tag}
    {returnTo}
    onclose={closeDialog}
    onsave={(v) => {
      if (d.tag) updateTag(d.tag.id, v);
      else {
        addTag(shelf.id, d.at, v);
        say(`札「${v.text}」を追加しました`);
      }
    }}
  />
{:else if dialog?.type === "move"}
  {@const d = dialog}
  <Modal title="別の本棚へ移動" {returnTo} onclose={closeDialog} onsubmit={() => submitMove(d.index)}>
    <fieldset class="radios">
      <legend>{nameOf(shelf.items[d.index])}の移動先</legend>
      {#each library.data.shelves.filter((s) => s.id !== shelf.id) as s (s.id)}
        <label><input type="radio" bind:group={dest} value={s.id} /> {s.name}（{bookCount(s.items)}冊）</label>
      {/each}
    </fieldset>
    {#snippet footer()}
      <button type="button" class="btn" onclick={closeDialog}>キャンセル</button>
      <button type="submit" class="btn btn-primary">移動</button>
    {/snippet}
  </Modal>
{:else if dialog?.type === "info" && library.data.books[dialog.bookId]}
  {@const b = library.data.books[dialog.bookId]}
  <Modal title="書誌情報" {returnTo} onclose={closeDialog} onsubmit={closeDialog}>
    <dl class="biblio">
      <dt>題名</dt><dd>{b.title}</dd>
      <dt>著者</dt><dd>{b.author || "—"}</dd>
      <dt>文字数</dt><dd>{b.charCount.toLocaleString()}字</dd>
      <dt>取り込んだ日時</dt><dd>{dateText(b.addedAt)}</dd>
      <dt>図書カード</dt><dd>{#if b.cardUrl}<code>{b.cardUrl}</code>{:else}—{/if}</dd>
      <dt>本のID</dt><dd><code>{b.bookId}</code></dd>
    </dl>
    {#snippet footer()}
      <button type="submit" class="btn btn-primary">閉じる</button>
    {/snippet}
  </Modal>
{:else if dialog?.type === "deleteBook"}
  {@const id = dialog.bookId}
  <Modal title="本を削除" {returnTo} onclose={closeDialog} onsubmit={() => confirmDeleteBook(id)}>
    <p>
      「{library.data.books[id]?.title}」を削除します。本文と、この本のしおり・ハイライト・メモも削除され、元に戻せません。開いているタブは閉じます。
    </p>
    {#snippet footer()}
      <button type="button" class="btn" onclick={closeDialog}>キャンセル</button>
      <button type="submit" class="btn btn-danger">削除する</button>
    {/snippet}
  </Modal>
{:else if dialog?.type === "newShelf"}
  <Modal
    title="本棚を追加"
    {returnTo}
    onclose={closeDialog}
    onsubmit={() => {
      const name = field.trim() || "新しい本棚";
      addShelf(name);
      closeDialog();
      say(`本棚「${name}」を追加しました`);
    }}
  >
    <label class="field">本棚の名前 <input type="text" bind:value={field} maxlength="40" placeholder="新しい本棚" /></label>
    {#snippet footer()}
      <button type="button" class="btn" onclick={closeDialog}>キャンセル</button>
      <button type="submit" class="btn btn-primary">追加</button>
    {/snippet}
  </Modal>
{:else if dialog?.type === "renameShelf"}
  {@const id = dialog.shelfId}
  <Modal
    title="本棚の名前を変更"
    {returnTo}
    onclose={closeDialog}
    onsubmit={() => {
      if (!field.trim()) return;
      renameShelf(id, field);
      closeDialog();
    }}
  >
    <label class="field">本棚の名前 <input type="text" bind:value={field} maxlength="40" required /></label>
    {#snippet footer()}
      <button type="button" class="btn" onclick={closeDialog}>キャンセル</button>
      <button type="submit" class="btn btn-primary">変更</button>
    {/snippet}
  </Modal>
{:else if dialog?.type === "deleteShelf"}
  {@const id = dialog.shelfId}
  {@const s = library.data.shelves.find((x) => x.id === id)}
  {#if s}
    <Modal
      title="本棚を削除"
      {returnTo}
      onclose={closeDialog}
      onsubmit={() => {
        const name = s.name;
        deleteShelf(id, dest);
        closeDialog();
        say(`本棚「${name}」を削除しました`);
        // 操作元のボタンが消えるので、選択中の本棚へフォーカスを移す
        tick().then(() => document.querySelector<HTMLElement>(".shelf-btn[aria-current]")?.focus());
      }}
    >
      {#if bookCount(s.items)}
        <p>
          「{s.name}」を削除します。並んでいる{bookCount(s.items)}冊の本は、選んだ本棚の最後に移します（本は削除されません）。{s.items.length >
          bookCount(s.items)
            ? "札は削除されます。"
            : ""}
        </p>
        <fieldset class="radios">
          <legend>本の移動先</legend>
          {#each library.data.shelves.filter((x) => x.id !== id) as o (o.id)}
            <label><input type="radio" bind:group={dest} value={o.id} /> {o.name}</label>
          {/each}
        </fieldset>
      {:else}
        <p>「{s.name}」を削除します。{s.items.length ? "札は削除されます。" : ""}</p>
      {/if}
      {#snippet footer()}
        <button type="button" class="btn" onclick={closeDialog}>キャンセル</button>
        <button type="submit" class="btn btn-danger">削除する</button>
      {/snippet}
    </Modal>
  {/if}
{/if}

<style>
  .root {
    --row: 212px;
    --board: 18px;
    height: 100%;
    display: grid;
    grid-template-columns: 240px 1fr;
    background: var(--wood-100);
  }
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 20px 12px;
    border-inline-end: 1px solid var(--line-soft);
    background: var(--surface);
    overflow: auto;
  }
  .sidebar h2 {
    margin: 0 8px 4px;
    font-size: var(--font-size-md);
    color: var(--color-accent);
  }
  .shelf-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .shelf-list li {
    display: flex;
    align-items: center;
    border-radius: var(--radius);
  }
  .shelf-list li.current {
    background: var(--sky-100);
  }
  .shelf-list li.drop {
    outline: 3px dashed var(--color-primary);
    outline-offset: -3px;
    background: var(--sky-50);
  }
  .shelf-btn {
    flex: 1;
    min-width: 0;
    min-height: var(--hit);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    text-align: start;
  }
  .shelf-btn[aria-current="true"] {
    font-weight: bold;
    box-shadow: inset 4px 0 0 var(--color-primary);
  }
  .shelf-btn:hover {
    background: rgb(0 0 0 / 0.05);
  }
  .shelf-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
  }
  .more {
    width: 40px;
    height: 40px;
    font-size: 18px;
  }
  .add-shelf {
    margin-top: 4px;
  }
  .info {
    margin-top: auto;
    font-size: 13px;
    color: var(--ink-muted);
    word-break: break-all;
  }
  .error {
    color: var(--error);
  }

  .main {
    min-width: 0;
    display: grid;
    grid-template-rows: auto 1fr;
  }
  header {
    padding: 20px 28px 8px;
  }
  .title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 24px;
    margin-bottom: 8px;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    color: var(--color-accent);
  }
  .sub {
    margin-inline-start: 12px;
    font-size: var(--font-size-sm);
    font-weight: normal;
    color: var(--ink-muted);
  }
  .find {
    margin-inline-start: auto;
  }
  .find input {
    width: 280px;
    max-width: 100%;
    min-height: var(--hit);
    padding: 0 12px;
    font: inherit;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .status p {
    margin: 6px 0 0;
    font-size: var(--font-size-sm);
  }
  progress {
    width: 320px;
    accent-color: var(--color-primary);
  }
  .errors {
    font-size: var(--font-size-sm);
  }

  .scroller {
    min-height: 0;
    overflow: auto;
    padding: 8px 28px 32px;
  }
  .help {
    margin: 0 0 10px;
    font-size: 13px;
    color: var(--ink-muted);
  }
  /* 本棚: 1段 = 上の隙間 14px + 本 180px + 棚板 18px */
  .case {
    position: relative;
    list-style: none;
    margin: 0;
    padding: 0 16px;
    min-height: var(--row);
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    column-gap: 2px;
    border: 14px solid var(--wood-700);
    border-top-width: 16px;
    border-bottom-width: 0;
    border-radius: 6px 6px 0 0;
    background:
      repeating-linear-gradient(
        to bottom,
        transparent 0 calc(var(--row) - var(--board)),
        #c08a52 calc(var(--row) - var(--board)) calc(var(--row) - var(--board) + 3px),
        var(--wood-500) calc(var(--row) - var(--board) + 3px) calc(var(--row) - 4px),
        #7d5330 calc(var(--row) - 4px) var(--row)
      ),
      linear-gradient(#e3d2bb, #efe3d2);
    box-shadow: inset 0 8px 12px -8px rgb(0 0 0 / 0.35);
  }
  .case li {
    height: 180px;
    margin: 14px 0 var(--board);
    display: flex;
    align-items: flex-end;
    transition: opacity 0.15s;
  }
  .case li:has(:global(.cover)),
  .case li:has(:global(.tag)) {
    margin-inline: 6px;
  }
  .case li.dim {
    opacity: 0.3;
  }
  .case li.lifted {
    opacity: 0.25;
  }
  /* 本文が手元に無い本: 淡く表示し、色だけに頼らず「未取得」の札も付ける */
  .case li.missing .item {
    position: relative;
    opacity: 0.55;
    filter: saturate(0.4);
  }
  .case li.missing .item::after {
    content: "未取得";
    position: absolute;
    left: 50%;
    bottom: 6px;
    transform: translateX(-50%);
    padding: 1px 3px;
    border-radius: 3px;
    background: #fff;
    color: var(--ink);
    font-size: 10px;
    line-height: 1.2;
    writing-mode: vertical-rl;
    white-space: nowrap;
  }
  .case li[aria-busy="true"] .item {
    animation: pulse 1s ease-in-out infinite alternate;
  }
  @keyframes pulse {
    to {
      opacity: 0.25;
    }
  }
  .item {
    padding: 0;
    border: none;
    background: none;
    display: block;
    border-radius: 3px;
    transition: transform 0.12s;
    touch-action: none;
  }
  .item:hover {
    transform: translateY(-4px);
  }
  .case.dragging .item {
    transition: none;
  }
  .case.dragging .item:hover {
    transform: none;
  }
  .marker {
    position: absolute;
    width: 4px;
    margin-left: -1px;
    background: var(--color-primary);
    border-radius: 2px;
    box-shadow: 0 0 0 2px #fff;
    pointer-events: none;
  }
  .empty {
    max-width: 640px;
  }
  .ghosts {
    position: fixed;
    inset: 0;
    pointer-events: none;
    z-index: 40;
  }
  .ghosts > :global(*) {
    position: absolute;
    left: 0;
    top: 0;
    opacity: 0.85;
    filter: drop-shadow(0 6px 10px rgb(0 0 0 / 0.35));
  }

  .radios {
    border: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .radios legend {
    font-weight: bold;
    margin-bottom: 4px;
  }
  .radios label {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-weight: bold;
  }
  .field input {
    min-height: 44px;
    padding: 0 12px;
    font: inherit;
    font-weight: normal;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .biblio {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 16px;
    margin: 0;
  }
  .biblio dt {
    font-weight: bold;
    color: var(--ink-muted);
  }
  .biblio dd {
    margin: 0;
    word-break: break-all;
  }
</style>
