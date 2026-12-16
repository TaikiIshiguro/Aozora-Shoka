<!-- 本ごとの色設定（表紙色・タイトル文字色）。コントラスト比 4.5:1 未満なら警告する -->
<script lang="ts">
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import ItemFace from "./ItemFace.svelte";
  import { AUTO_COLORS, bookColors, setBookColors, type BookEntry } from "../library.svelte";
  import { contrastRatio } from "../reader/contrast";

  let { book, returnTo, onclose }: { book: BookEntry; returnTo?: HTMLElement | null; onclose: () => void } = $props();

  const init = untrack(() => bookColors(book)); // 開いた時点の色から編集する
  let cover = $state(init.cover);
  let ink = $state(init.title);
  const ratio = $derived(contrastRatio(cover, ink));

  function save() {
    setBookColors(book.bookId, cover, ink);
    onclose();
  }
  function reset() {
    setBookColors(book.bookId, undefined, undefined);
    onclose();
  }
</script>

<Modal title="「{book.title}」の色" {returnTo} {onclose} onsubmit={save}>
  <div class="preview" aria-hidden="true">
    <ItemFace kind="spine" title={book.title} chars={book.charCount} {cover} {ink} />
    <ItemFace kind="cover" title={book.title} author={book.author} {cover} {ink} />
  </div>

  <fieldset>
    <legend>配色の見本</legend>
    <div class="swatches">
      {#each AUTO_COLORS as [c, t], i (i)}
        <button
          type="button"
          class="swatch"
          style:background={c}
          style:color={t}
          aria-label="見本{i + 1}"
          aria-pressed={c === cover && t === ink}
          onclick={() => ((cover = c), (ink = t))}>文</button
        >
      {/each}
    </div>
  </fieldset>

  <div class="pickers">
    <label>表紙の色 <input type="color" bind:value={cover} /></label>
    <label>タイトル文字の色 <input type="color" bind:value={ink} /></label>
  </div>

  <p class:warn={ratio < 4.5} role={ratio < 4.5 ? "alert" : undefined}>
    コントラスト比 {ratio.toFixed(1)} : 1
    {#if ratio < 4.5}— 4.5 : 1 未満のため、タイトルが読みにくくなります。{/if}
  </p>

  {#snippet footer()}
    <button type="button" class="btn" onclick={reset}>自動の配色に戻す</button>
    <button type="button" class="btn" onclick={onclose}>キャンセル</button>
    <button type="submit" class="btn btn-primary">保存</button>
  {/snippet}
</Modal>

<style>
  .preview {
    display: flex;
    gap: 16px;
    align-items: flex-end;
    justify-content: center;
    padding: 16px;
    background: var(--wood-100);
    border-radius: var(--radius);
  }
  fieldset {
    border: none;
    padding: 0;
    margin: 0;
  }
  legend {
    font-weight: bold;
    margin-bottom: 6px;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .swatch {
    width: 44px;
    height: 44px;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-family: serif;
    font-weight: bold;
  }
  .swatch[aria-pressed="true"] {
    outline: 3px solid var(--color-primary);
    outline-offset: 2px;
  }
  .pickers {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .pickers label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  input[type="color"] {
    width: 56px;
    height: 44px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--surface);
  }
  p {
    margin: 0;
  }
  .warn {
    color: var(--error);
    font-weight: bold;
  }
</style>
