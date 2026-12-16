<!-- 作品を探す: 作品リストの取得・検索・ダウンロード -->
<script lang="ts">
  import { onMount } from "svelte";
  import { catalogSearch, catalogStatus, catalogUpdate, downloadWork, pickFiles, importPaths, type CatalogStatus, type Work } from "../api";
  import { addBooks, hasBook } from "../library.svelte";

  let { onOpen }: { onOpen: (bookId: string) => void } = $props();

  const KANA = ["新字新仮名", "新字旧仮名", "旧字旧仮名", "旧字新仮名", "その他"];

  let status = $state<CatalogStatus | null>(null);
  let busy = $state("");
  let error = $state("");
  let query = $state("");
  let kana = $state("");
  let person = $state<{ id: string; name: string } | null>(null);
  let results = $state<Work[]>([]);
  let total = $state(0);
  let downloading = $state<Record<string, "busy" | "done" | string>>({});

  onMount(async () => {
    try {
      status = await catalogStatus();
    } catch (e) {
      error = String(e);
    }
  });

  async function update() {
    busy = "作品リストを取得しています…";
    error = "";
    try {
      status = await catalogUpdate();
      runSearch();
    } catch (e) {
      error = String(e);
    } finally {
      busy = "";
    }
  }

  async function importList() {
    error = "";
    try {
      const paths = await pickFiles(false);
      if (!paths.length) return;
      busy = "作品リストを取り込んでいます…";
      const r = await importPaths(paths);
      if (r.catalog) status = r.catalog;
      const metas = r.results.flatMap((x) => (x.meta ? [x.meta] : []));
      if (metas.length) addBooks(metas);
      runSearch();
    } catch (e) {
      error = String(e);
    } finally {
      busy = "";
    }
  }

  let timer = 0;
  let seq = 0;
  function runSearch() {
    clearTimeout(timer);
    timer = window.setTimeout(async () => {
      const my = ++seq;
      const r = await catalogSearch(query, kana, person?.id ?? "");
      if (my !== seq) return; // 古い結果は捨てる
      results = r.works;
      total = r.total;
    }, 120);
  }

  $effect(() => {
    void query;
    void kana;
    void person;
    if (status?.loaded) runSearch();
  });

  async function download(w: Work) {
    downloading[w.id] = "busy";
    try {
      const meta = await downloadWork(w.id);
      addBooks([meta]);
      downloading[w.id] = "done";
    } catch (e) {
      downloading[w.id] = String(e);
    }
  }

  function authorsOf(w: Work) {
    return w.persons.filter((p) => p.role === "著者");
  }

  function fmtDate(ms: number | null) {
    if (!ms) return "";
    const d = new Date(ms);
    return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`;
  }
</script>

<section class="search" aria-labelledby="search-h">
  <header>
    <h1 id="search-h">作品を探す</h1>
    <p class="status" aria-live="polite">
      {#if busy}
        {busy}
      {:else if status?.loaded}
        作品リスト: {status.count.toLocaleString()}作品（{fmtDate(status.updated)}取得）
      {:else if status}
        作品リストがまだありません。
      {/if}
    </p>
    <div class="actions">
      <button class="btn" onclick={update} disabled={!!busy}>{status?.loaded ? "作品リストを更新" : "作品リストを取得"}</button>
      <button class="btn" onclick={importList} disabled={!!busy}>リストファイルを取り込む</button>
    </div>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </header>

  {#if status?.loaded}
    <div class="form" role="search">
      <label class="q">
        <span>作品名・著者名・読み</span>
        <input type="search" bind:value={query} placeholder="例: 銀河鉄道 / みやざわ / 芥川 羅生門" />
      </label>
      <label>
        <span>文字遣い</span>
        <select bind:value={kana}>
          <option value="">すべて</option>
          {#each KANA as k (k)}<option value={k}>{k}</option>{/each}
        </select>
      </label>
    </div>
    {#if person}
      <p class="chip">
        著者: {person.name}の作品
        <button class="btn-icon" aria-label="著者の絞り込みを解除" onclick={() => (person = null)}>×</button>
      </p>
    {/if}

    <p class="count" aria-live="polite">
      {#if query || person}
        {total.toLocaleString()}件{total > results.length ? `（上位${results.length}件を表示）` : ""}
      {/if}
    </p>

    {#if results.length}
      <table>
        <thead>
          <tr><th scope="col">作品名</th><th scope="col">著者</th><th scope="col">文字遣い</th><th scope="col"><span class="visually-hidden">操作</span></th></tr>
        </thead>
        <tbody>
          {#each results as w (w.id)}
            {@const state = downloading[w.id]}
            {@const owned = hasBook(w.id)}
            <tr>
              <td>
                <span class="title">{w.title}</span>
                {#if w.subtitle}<span class="sub">{w.subtitle}</span>{/if}
                <span class="yomi">{w.titleYomi}</span>
              </td>
              <td>
                {#each authorsOf(w) as p, i (p.id)}
                  {#if i > 0}、{/if}
                  <button class="link" onclick={() => (person = { id: p.id, name: p.name })}>{p.name}</button>
                {/each}
                {#each w.persons.filter((p) => p.role !== "著者") as p (p.id)}
                  <span class="role">（{p.role}: {p.name}）</span>
                {/each}
              </td>
              <td class="kana">{w.kana}</td>
              <td class="op">
                {#if owned}
                  <button class="btn" onclick={() => onOpen(w.id)}>読む</button>
                {:else if state === "busy"}
                  <span role="status">取得中…</span>
                {:else}
                  <button class="btn btn-primary" onclick={() => download(w)}>取り込む</button>
                  {#if state && state !== "done"}<p class="error" role="alert">{state}</p>{/if}
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/if}
</section>

<style>
  .search {
    height: 100%;
    overflow: auto;
    padding: 24px 32px;
  }
  /* 大きな画面でも横に広がりすぎないように */
  .search > :global(*) {
    max-width: 1200px;
  }
  h1 {
    margin: 0 0 4px;
    font-size: 24px;
    color: var(--color-accent);
  }
  .status {
    margin: 0 0 8px;
    color: var(--ink-muted);
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .form {
    display: flex;
    gap: 16px;
    margin-top: 20px;
    flex-wrap: wrap;
  }
  .form label {
    display: grid;
    gap: 4px;
    font-size: var(--font-size-sm);
    font-weight: bold;
  }
  .form .q {
    flex: 1;
    min-width: 280px;
  }
  input,
  select {
    min-height: var(--hit);
    font: inherit;
    font-weight: normal;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 12px 0 0;
    padding: 0 0 0 12px;
    border-radius: 999px;
    background: var(--sky-100);
  }
  .chip .btn-icon {
    width: 36px;
    height: 36px;
  }
  .count {
    min-height: 1.7em;
    margin: 12px 0 4px;
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    text-align: start;
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
    border-bottom: 2px solid var(--line-soft);
    padding: 6px 8px;
  }
  td {
    padding: 8px;
    border-bottom: 1px solid var(--line-soft);
    vertical-align: middle;
  }
  .title {
    font-weight: bold;
  }
  .sub {
    margin-inline-start: 0.5em;
  }
  .yomi {
    display: block;
    font-size: 12px;
    color: var(--ink-muted);
  }
  .role {
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
  }
  .kana {
    font-size: var(--font-size-sm);
    white-space: nowrap;
  }
  .op {
    text-align: end;
    white-space: nowrap;
  }
  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--color-primary);
    text-decoration: underline;
    min-height: 32px;
  }
  .error {
    color: var(--error);
    font-size: var(--font-size-sm);
    margin: 4px 0 0;
    white-space: normal;
  }
</style>
