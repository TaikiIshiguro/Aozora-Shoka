<!-- しおりの一覧（名前・位置・作成日）。押すと移動、名前の変更と削除ができる -->
<script lang="ts">
  import { tick } from "svelte";
  import type { Bookmark } from "../annotations.svelte";

  let {
    bookmarks,
    percentOf,
    editId = $bindable(null),
    onJump,
    onRename,
    onDelete,
  }: {
    bookmarks: Bookmark[];
    percentOf: (offset: number) => number;
    editId?: string | null;
    onJump: (offset: number) => void;
    onRename: (id: string, name: string) => void;
    onDelete: (id: string) => void;
  } = $props();

  const sorted = $derived([...bookmarks].sort((a, b) => a.at.offset - b.at.offset));
  let draft = $state("");
  let listEl: HTMLUListElement | undefined = $state();

  // 編集を始めたら入力欄へフォーカス
  $effect(() => {
    const id = editId;
    if (!id) return;
    draft = bookmarks.find((b) => b.id === id)?.name ?? "";
    tick().then(() => {
      const input = listEl?.querySelector<HTMLInputElement>(`input[data-id="${id}"]`);
      input?.focus();
      input?.select();
    });
  });

  function finish(id: string, save: boolean) {
    if (save && draft.trim()) onRename(id, draft.trim());
    editId = null;
    tick().then(() => listEl?.querySelector<HTMLElement>(`[data-row="${id}"] .jump`)?.focus());
  }

  const dateText = (ms: number) => new Date(ms).toLocaleDateString("ja-JP");
</script>

{#if sorted.length === 0}
  <p class="muted">しおりはまだありません。下の「しおりを挟む」で、今のページに挟めます。</p>
{:else}
  <ul class="list" bind:this={listEl}>
    {#each sorted as b (b.id)}
      <li data-row={b.id}>
        {#if editId === b.id}
          <form
            class="edit"
            onsubmit={(e) => {
              e.preventDefault();
              finish(b.id, true);
            }}
          >
            <label>
              <span class="visually-hidden">しおりの名前</span>
              <input
                type="text"
                data-id={b.id}
                bind:value={draft}
                maxlength="60"
                onkeydown={(e) => {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    e.stopPropagation();
                    finish(b.id, false);
                  }
                }}
              />
            </label>
            <button class="btn small" type="submit">決定</button>
          </form>
        {:else}
          <button class="jump" onclick={() => onJump(b.at.offset)}>
            <span class="name">{b.name}</span>
            <span class="meta">{percentOf(b.at.offset)}%・{dateText(b.createdAt)}</span>
          </button>
          <div class="acts">
            <button class="btn small" onclick={() => (editId = b.id)} aria-label="「{b.name}」の名前を変更">名前変更</button>
            <button class="btn small danger" onclick={() => onDelete(b.id)} aria-label="「{b.name}」を削除">削除</button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li {
    border: 1px solid var(--line-soft);
    border-radius: var(--radius);
    padding: 4px;
  }
  .jump {
    width: 100%;
    min-height: 44px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 4px 8px;
    border: none;
    border-radius: 6px;
    background: none;
    text-align: start;
  }
  .jump:hover {
    background: var(--sky-50);
  }
  .name {
    font-weight: bold;
    word-break: break-all;
  }
  .meta {
    font-size: 13px;
    color: var(--ink-muted);
  }
  .acts {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
  }
  .edit {
    display: flex;
    gap: 6px;
    padding: 4px;
  }
  .edit label {
    flex: 1;
  }
  .edit input {
    width: 100%;
    min-height: 40px;
    padding: 0 8px;
    font: inherit;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .small {
    min-height: 36px;
    min-width: 0;
    padding: 0 10px;
    font-size: 13px;
  }
  .danger {
    color: var(--error);
  }
  .muted {
    color: var(--ink-muted);
  }
</style>
