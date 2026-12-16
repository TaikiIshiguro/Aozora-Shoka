<script lang="ts">
  import { onMount } from "svelte";
  import Reader from "./lib/reader/Reader.svelte";
  import ShelfView from "./lib/shelf/ShelfView.svelte";
  import SearchView from "./lib/search/SearchView.svelte";
  import SettingsView from "./lib/settings/SettingsView.svelte";
  import { onFileDrop, readBook } from "./lib/api";
  import { library, loadLibrary } from "./lib/library.svelte";
  import { dataInfo, flushWrites, inTauri, type DataInfo } from "./lib/storage";

  interface Tab {
    id: string;
    kind: "shelf" | "search" | "settings" | "reader";
    title: string;
    bookId?: string;
    html?: string;
  }

  let tabs = $state<Tab[]>([{ id: "shelf", kind: "shelf", title: "書架" }]);
  let activeId = $state("shelf");
  let info = $state<DataInfo | null>(null);
  let dropping = $state(false);
  let fullscreen = $state(false);
  let notice = $state("");
  let shelfView: ShelfView | undefined = $state();
  let seq = 0;

  onMount(() => {
    dataInfo().then((i) => (info = i));
    loadLibrary();
    const flush = () => void flushWrites();
    window.addEventListener("beforeunload", flush);
    let offDrop = () => {};
    onFileDrop(
      (paths) => {
        activeId = "shelf";
        shelfView?.importFrom(paths);
      },
      (on) => (dropping = on),
    ).then((off) => (offDrop = off));
    return () => {
      window.removeEventListener("beforeunload", flush);
      offDrop();
    };
  });

  /** 本を開く。newTab でなければ、既に開いているタブがあればそこへ切り替える */
  async function openBook(bookId: string, newTab = false) {
    notice = "";
    const open = !newTab && tabs.find((t) => t.bookId === bookId);
    if (open) {
      activeId = open.id;
      return;
    }
    try {
      const html = await readBook(bookId);
      const entry = library.data.books[bookId];
      const base = entry?.title ?? bookId;
      const same = tabs.filter((t) => t.bookId === bookId).length;
      const id = `tab-${++seq}`;
      tabs.push({ id, kind: "reader", title: same ? `${base} (${same + 1})` : base, bookId, html });
      activeId = id;
    } catch (e) {
      notice = String(e);
    }
  }

  /** 削除された本のタブを閉じる */
  function closeBookTabs(bookId: string) {
    for (const t of tabs.filter((t) => t.bookId === bookId)) closeTab(t.id);
  }

  function openSearch() {
    const t = tabs.find((t) => t.kind === "search");
    if (t) {
      activeId = t.id;
      return;
    }
    tabs.splice(1, 0, { id: "search", kind: "search", title: "作品を探す" });
    activeId = "search";
  }

  function openSettings() {
    if (!tabs.some((t) => t.kind === "settings")) tabs.push({ id: "settings", kind: "settings", title: "設定" });
    activeId = "settings";
  }

  async function setFullscreen(on: boolean) {
    fullscreen = on;
    try {
      if (inTauri) {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        await getCurrentWindow().setFullscreen(on);
      } else if (on && !document.fullscreenElement) {
        await document.documentElement.requestFullscreen();
      } else if (!on && document.fullscreenElement) {
        await document.exitFullscreen();
      }
    } catch (e) {
      console.error(e);
    }
  }

  // ブラウザ側で全画面が解除された場合（Esc など）に合わせる
  $effect(() => {
    const sync = () => {
      if (!inTauri && !document.fullscreenElement && fullscreen) fullscreen = false;
    };
    document.addEventListener("fullscreenchange", sync);
    return () => document.removeEventListener("fullscreenchange", sync);
  });

  // 全画面は読書タブでのみ
  $effect(() => {
    const t = tabs.find((t) => t.id === activeId);
    if (fullscreen && t?.kind !== "reader") void setFullscreen(false);
  });

  function closeTab(id: string) {
    const i = tabs.findIndex((t) => t.id === id);
    if (i <= 0) return; // 書架タブは閉じない
    tabs.splice(i, 1);
    if (activeId === id) activeId = tabs[Math.min(i, tabs.length - 1)].id;
  }

  function onKey(e: KeyboardEvent) {
    const reading = tabs.find((t) => t.id === activeId)?.kind === "reader";
    if (e.key === "F11" && reading) {
      void setFullscreen(!fullscreen);
      e.preventDefault();
    } else if (e.key === "Escape" && fullscreen && !(e.target as Element | null)?.closest?.(".panel")) {
      void setFullscreen(false);
    } else if (e.ctrlKey && e.key === "Tab") {
      const i = tabs.findIndex((t) => t.id === activeId);
      const n = tabs.length;
      activeId = tabs[(i + (e.shiftKey ? n - 1 : 1)) % n].id;
      e.preventDefault();
    } else if (e.ctrlKey && (e.key === "w" || e.key === "W")) {
      closeTab(activeId);
      e.preventDefault();
    }
  }

  function onTabKey(e: KeyboardEvent, i: number) {
    let j = -1;
    if (e.key === "ArrowRight") j = (i + 1) % tabs.length;
    else if (e.key === "ArrowLeft") j = (i - 1 + tabs.length) % tabs.length;
    else if (e.key === "Delete") closeTab(tabs[i].id);
    if (j >= 0) {
      activeId = tabs[j].id;
      document.getElementById(`tabbtn-${tabs[j].id}`)?.focus();
      e.preventDefault();
    }
  }

  const icon = (k: Tab["kind"]) => (k === "shelf" ? "📚 " : k === "search" ? "🔍 " : k === "settings" ? "⚙ " : "");
</script>

<svelte:window onkeydown={onKey} />

<div class="app" class:fs={fullscreen}>
  <!-- 開いているタブ（閉じるボタンを並べるため、tablist ではなくボタンの一覧にしている） -->
  <nav class="tabbar" aria-label="開いているタブ" hidden={fullscreen}>
    <ul class="tabs">
      {#each tabs as tab, i (tab.id)}
        <li class="tab" class:active={tab.id === activeId}>
          <button
            id="tabbtn-{tab.id}"
            class="tab-btn"
            aria-current={tab.id === activeId ? "page" : undefined}
            aria-keyshortcuts={tab.kind !== "shelf" ? "Delete" : undefined}
            title={tab.kind !== "shelf" ? `${tab.title}（Delete キーで閉じる）` : tab.title}
            onclick={() => (activeId = tab.id)}
            onkeydown={(e) => onTabKey(e, i)}
          >
            {icon(tab.kind)}{tab.title}
          </button>
          {#if tab.kind !== "shelf"}
            <button class="btn-icon close" tabindex="-1" aria-label="{tab.title}を閉じる" onclick={() => closeTab(tab.id)}>×</button>
          {/if}
        </li>
      {/each}
    </ul>
    <button class="btn-icon settings-btn" aria-label="設定" title="設定" onclick={openSettings}>⚙</button>
  </nav>

  {#each tabs as tab (tab.id)}
    <div class="tabpanel" id="panel-{tab.id}" role="region" aria-labelledby="tabbtn-{tab.id}" hidden={tab.id !== activeId}>
      {#if tab.kind === "shelf"}
        <ShelfView bind:this={shelfView} onOpen={openBook} onSearch={openSearch} onDeleted={closeBookTabs} {info} />
      {:else if tab.kind === "search"}
        <SearchView onOpen={openBook} />
      {:else if tab.kind === "settings"}
        <SettingsView
          {info}
          openBooks={tabs.filter((t) => t.kind === "reader").length}
          onBeforeImport={() => {
            for (const t of tabs.filter((t) => t.kind === "reader")) closeTab(t.id);
          }}
        />
      {:else}
        <Reader
          bookId={tab.bookId!}
          html={tab.html!}
          active={tab.id === activeId}
          fullscreen={fullscreen && tab.id === activeId}
          onFullscreen={() => setFullscreen(!fullscreen)}
        />
      {/if}
    </div>
  {/each}

  {#if notice}<p class="notice" role="alert">{notice}</p>{/if}
  {#if dropping}
    <div class="drop" aria-hidden="true"><p>ここにドロップして取り込む</p></div>
  {/if}
</div>

<style>
  .app {
    position: relative;
    display: grid;
    grid-template-rows: auto 1fr;
    height: 100%;
  }
  .app.fs {
    grid-template-rows: 1fr;
  }
  .tabbar[hidden] {
    display: none;
  }
  .settings-btn {
    margin-inline-start: auto;
    width: 40px;
    height: 40px;
    color: #fff;
    font-size: 20px;
    flex: none;
  }
  .settings-btn:hover {
    background: rgb(255 255 255 / 0.15);
  }
  .tabbar {
    display: flex;
    gap: 2px;
    padding: 6px 8px 0;
    background: var(--wood-700);
    overflow-x: auto;
  }
  .tab {
    display: flex;
    align-items: center;
    border-radius: 8px 8px 0 0;
    background: var(--wood-300);
    max-width: 240px;
    flex: none;
  }
  .tab.active {
    background: var(--surface);
  }
  .tabs {
    display: flex;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }
  .tab .tab-btn {
    min-height: 40px;
    padding: 0 14px;
    border: none;
    background: transparent;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .close {
    width: 32px;
    height: 32px;
    margin-right: 4px;
    font-size: 18px;
  }
  .tabpanel {
    min-height: 0;
    background: var(--surface);
  }
  .tabpanel[hidden] {
    display: none;
  }
  .notice {
    position: absolute;
    left: 50%;
    bottom: 16px;
    transform: translateX(-50%);
    margin: 0;
    padding: 10px 16px;
    background: var(--ink);
    color: #fff;
    border-radius: var(--radius);
  }
  .drop {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(11 95 165 / 0.15);
    border: 4px dashed var(--color-primary);
    pointer-events: none;
  }
  .drop p {
    padding: 16px 24px;
    background: var(--surface);
    border-radius: var(--radius);
    font-size: var(--font-size-lg);
    font-weight: bold;
  }
</style>
