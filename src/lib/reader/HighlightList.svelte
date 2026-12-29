<!-- ハイライトとメモの一覧（色・抜粋・メモ・位置）。色で絞り込み、押すと移動、メモの編集と削除 -->
<script lang="ts">
  import type { Highlight, HighlightColor } from "../annotations.svelte";
  import { HIGHLIGHT_COLORS, colorLabel } from "./annot";

  let {
    highlights,
    percentOf,
    onJump,
    onMemo,
    onDelete,
  }: {
    highlights: Highlight[];
    percentOf: (offset: number) => number;
    onJump: (offset: number) => void;
    onMemo: (id: string) => void;
    onDelete: (id: string) => void;
  } = $props();

  let filter = $state<HighlightColor | "all" | "memo">("all");
  const sorted = $derived(
    [...highlights]
      .filter((h) => filter === "all" || (filter === "memo" ? !!h.note : h.color === filter))
      .sort((a, b) => a.range[0].offset - b.range[0].offset),
  );
  const pattern = (c: HighlightColor) => HIGHLIGHT_COLORS.find((x) => x.value === c);
</script>

{#if highlights.length === 0}
  <p class="muted">ハイライトはまだありません。本文の文字を選ぶと、線を引いたりメモを付けたりできます。</p>
{:else}
  <fieldset class="filter">
    <legend class="visually-hidden">表示するハイライト</legend>
    <label><input type="radio" bind:group={filter} value="all" /> すべて</label>
    <label><input type="radio" bind:group={filter} value="memo" /> メモあり</label>
    {#each HIGHLIGHT_COLORS as c (c.value)}
      <label class="chip">
        <input type="radio" bind:group={filter} value={c.value} />
        <span class="dot" style:background={c.swatch} aria-hidden="true"></span>{c.label}
      </label>
    {/each}
  </fieldset>
  <p class="count" aria-live="polite">{sorted.length}件</p>
  <ul class="list">
    {#each sorted as h (h.id)}
      {@const p = pattern(h.color)}
      <li>
        <button class="jump" onclick={() => onJump(h.range[0].offset)}>
          <span class="excerpt hl-{h.color}">{h.text || "（抜粋なし）"}</span>
          {#if h.note}<span class="note"><span class="visually-hidden">メモ: </span>{h.note}</span>{/if}
          <span class="meta"><span class="dot" style:background={p?.swatch} aria-hidden="true"></span>{colorLabel(h.color)}（{p?.pattern}）・{percentOf(h.range[0].offset)}%</span>
        </button>
        <div class="acts">
          <button class="btn small" onclick={() => onMemo(h.id)}>{h.note ? "メモを編集" : "メモを付ける"}</button>
          <button class="btn small danger" onclick={() => onDelete(h.id)} aria-label="ハイライト「{h.text?.slice(0, 20)}」を削除">削除</button>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .filter {
    border: none;
    margin: 0 0 4px;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
  }
  .filter label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 32px;
  }
  .dot {
    display: inline-block;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 1px solid var(--line);
  }
  .count {
    margin: 0 0 6px;
    font-size: 13px;
    color: var(--ink-muted);
  }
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
    gap: 2px;
    padding: 4px 8px;
    border: none;
    border-radius: 6px;
    background: none;
    text-align: start;
  }
  .jump:hover {
    background: var(--sky-50);
  }
  .excerpt {
    word-break: break-all;
    text-decoration-line: underline;
    text-decoration-thickness: 2px;
    text-underline-offset: 3px;
  }
  .hl-yellow {
    text-decoration-style: solid;
  }
  .hl-sky {
    text-decoration-style: double;
  }
  .hl-pink {
    text-decoration-style: wavy;
  }
  .hl-green {
    text-decoration-style: dotted;
  }
  .hl-orange {
    text-decoration-style: dashed;
  }
  .note {
    white-space: pre-wrap;
    word-break: break-all;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--sky-50);
  }
  .meta {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    color: var(--ink-muted);
  }
  .acts {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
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
