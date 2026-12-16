<script lang="ts">
  import { onMount } from "svelte";
  import Reader from "./lib/reader/Reader.svelte";
  import { sampleBookHtml } from "./lib/reader/sample";
  import { dataInfo, flushWrites, type DataInfo } from "./lib/storage";

  interface Tab {
    id: string;
    kind: "shelf" | "reader";
    title: string;
    bookId?: string;
  }

  let tabs = $state<Tab[]>([{ id: "shelf", kind: "shelf", title: "書架" }]);
  let activeId = $state("shelf");
  let info = $state<DataInfo | null>(null);
  let seq = 0;
  const sampleHtml = sampleBookHtml();

  onMount(() => {
    dataInfo().then((i) => (info = i));
    const flush = () => void flushWrites();
    window.addEventListener("beforeunload", flush);
    return () => window.removeEventListener("beforeunload", flush);
  });

  function openSample() {
    const id = `tab-${++seq}`;
    const sameCount = tabs.filter((t) => t.bookId === "sample").length;
    tabs.push({ id, kind: "reader", title: sameCount ? `空を映す本 (${sameCount + 1})` : "空を映す本", bookId: "sample" });
    activeId = id;
  }

  function closeTab(id: string) {
    const i = tabs.findIndex((t) => t.id === id);
    if (i <= 0) return; // 書架タブは閉じない
    tabs.splice(i, 1);
    if (activeId === id) activeId = tabs[Math.min(i, tabs.length - 1)].id;
  }

  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey && e.key === "Tab") {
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
</script>

<svelte:window onkeydown={onKey} />

<div class="app">
  <div class="tabbar" role="tablist" aria-label="開いているタブ">
    {#each tabs as tab, i (tab.id)}
      <div class="tab" class:active={tab.id === activeId}>
        <button
          id="tabbtn-{tab.id}"
          role="tab"
          aria-selected={tab.id === activeId}
          aria-controls="panel-{tab.id}"
          tabindex={tab.id === activeId ? 0 : -1}
          onclick={() => (activeId = tab.id)}
          onkeydown={(e) => onTabKey(e, i)}
        >
          {tab.kind === "shelf" ? "📚 " : ""}{tab.title}
        </button>
        {#if tab.kind !== "shelf"}
          <button class="btn-icon close" aria-label="{tab.title}を閉じる" onclick={() => closeTab(tab.id)}>×</button>
        {/if}
      </div>
    {/each}
  </div>

  {#each tabs as tab (tab.id)}
    <div class="tabpanel" id="panel-{tab.id}" role="tabpanel" aria-labelledby="tabbtn-{tab.id}" hidden={tab.id !== activeId}>
      {#if tab.kind === "shelf"}
        <section class="shelf-placeholder">
          <h1>青空書架</h1>
          <p>フェーズ0（組版エンジンの試作）です。書架はフェーズ3で実装します。</p>
          <button class="btn btn-primary" onclick={openSample}>サンプルを新しいタブで開く</button>
          {#if info}
            <p class="info">
              データ保存先: <code>{info.root}</code>
              {#if !info.writable}
                <br /><strong class="error" role="alert">
                  このフォルダに書き込めません（{info.error}）。EXE を書き込み可能な場所（デスクトップやドキュメントなど）へ移動してください。
                </strong>
              {/if}
            </p>
          {/if}
        </section>
      {:else}
        <Reader bookId={tab.bookId!} html={sampleHtml} active={tab.id === activeId} />
      {/if}
    </div>
  {/each}
</div>

<style>
  .app {
    display: grid;
    grid-template-rows: auto 1fr;
    height: 100%;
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
  }
  .tab.active {
    background: var(--surface);
  }
  .tab button[role="tab"] {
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
  .shelf-placeholder {
    padding: 32px;
    max-width: 720px;
  }
  .shelf-placeholder h1 {
    color: var(--color-accent);
  }
  .info {
    margin-top: 24px;
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
  }
  .error {
    color: var(--error);
  }
</style>
