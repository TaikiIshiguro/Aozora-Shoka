<!-- 書架（フェーズ1の仮表示: 一覧）。本棚の見た目はフェーズ3で実装 -->
<script lang="ts">
  import { importPaths, onImportProgress, pickFiles, type ImportProgress } from "../api";
  import { addBooks, library } from "../library.svelte";
  import type { DataInfo } from "../storage";

  let { onOpen, onSearch, info }: { onOpen: (bookId: string) => void; onSearch: () => void; info: DataInfo | null } = $props();

  let message = $state("");
  let errors = $state<{ path: string; error: string }[]>([]);
  let progress = $state<ImportProgress | null>(null);

  const books = $derived(
    library.data.shelves[0].items.flatMap((i) => (i.kind === "book" && library.data.books[i.bookId] ? [library.data.books[i.bookId]] : [])),
  );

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
      message = `${metas.length}冊を取り込みました${errors.length ? `（${errors.length}件は失敗）` : ""}${r.catalog ? "。作品リストも取り込みました" : ""}`;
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
</script>

<section class="shelf" aria-labelledby="shelf-h">
  <header>
    <h1 id="shelf-h">書架</h1>
    <div class="actions">
      <button class="btn btn-primary" onclick={onSearch}>作品を探す</button>
      <button class="btn" onclick={() => pick(false)}>ファイルから取り込む</button>
      <button class="btn" onclick={() => pick(true)}>フォルダから取り込む</button>
    </div>
    <p class="hint">青空文庫の zip・txt・html ファイルや、それらを含むフォルダをウィンドウにドラッグ&ドロップしても取り込めます。</p>
    <div aria-live="polite">
      {#if progress}
        <p>取り込み中: {progress.done} / {progress.total} {progress.name}</p>
        <progress max={progress.total} value={progress.done}></progress>
      {:else if message}
        <p>{message}</p>
      {/if}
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

  {#if books.length === 0}
    <p class="empty">まだ本がありません。「作品を探す」から青空文庫の作品を取り込んでください。</p>
  {:else}
    <ul class="list">
      {#each books as b (b.bookId)}
        <li>
          <button class="book" onclick={() => onOpen(b.bookId)}>
            <span class="title">{b.title}</span>
            <span class="author">{b.author}</span>
            <span class="chars">{b.charCount.toLocaleString()}字</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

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

<style>
  .shelf {
    height: 100%;
    overflow: auto;
    padding: 24px 32px;
    background: var(--wood-100);
  }
  h1 {
    margin: 0 0 8px;
    font-size: 24px;
    color: var(--color-accent);
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .hint,
  .info {
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
  }
  progress {
    width: 320px;
    accent-color: var(--color-primary);
  }
  .errors {
    font-size: var(--font-size-sm);
  }
  .empty {
    margin-top: 32px;
  }
  .list {
    list-style: none;
    padding: 0;
    margin: 16px 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 8px;
  }
  .book {
    width: 100%;
    min-height: 64px;
    display: grid;
    grid-template-columns: 1fr auto;
    text-align: start;
    gap: 0 8px;
    padding: 10px 14px;
    border: 1px solid var(--line-soft);
    border-inline-start: 6px solid var(--wood-700);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .book:hover {
    background: var(--sky-50);
  }
  .title {
    font-weight: bold;
    grid-column: 1 / -1;
  }
  .author,
  .chars {
    font-size: var(--font-size-sm);
    color: var(--ink-muted);
  }
  .error {
    color: var(--error);
  }
</style>
