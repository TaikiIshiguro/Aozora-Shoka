<!--
  本文の選択時・ハイライトのクリック時に出るミニツールバー（WAI-ARIA の toolbar パターン）。
  左右キーでボタン間を移動、Esc で閉じる。ボタンを押しても本文の選択が外れないよう mousedown を止める。
-->
<script lang="ts">
  import { onMount } from "svelte";
  import type { HighlightColor } from "../annotations.svelte";
  import { HIGHLIGHT_COLORS } from "./annot";

  let {
    x,
    y,
    below,
    mode,
    color,
    note,
    focus = false,
    onColor,
    onMemo,
    onCopy,
    onDelete,
    onclose,
  }: {
    x: number;
    y: number;
    below: boolean;
    mode: "new" | "edit";
    color?: HighlightColor;
    note?: string;
    focus?: boolean;
    onColor: (c: HighlightColor) => void;
    onMemo: () => void;
    onCopy: () => void;
    onDelete?: () => void;
    onclose: () => void;
  } = $props();

  let el: HTMLDivElement;
  const buttons = () => [...el.querySelectorAll<HTMLButtonElement>("button")];

  /** 実際の幅に合わせて、親（読書画面）からはみ出さない位置へ寄せる */
  let left = $state(0);
  $effect(() => {
    const parentW = el.offsetParent?.clientWidth ?? innerWidth;
    const half = el.offsetWidth / 2;
    left = Math.max(half + 8, Math.min(parentW - half - 8, x));
  });

  onMount(() => {
    if (focus) buttons()[0]?.focus();
  });

  function onKey(e: KeyboardEvent) {
    const bs = buttons();
    const i = bs.indexOf(document.activeElement as HTMLButtonElement);
    let j = -1;
    if (e.key === "ArrowRight" || e.key === "ArrowDown") j = (i + 1) % bs.length;
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") j = (i - 1 + bs.length) % bs.length;
    else if (e.key === "Home") j = 0;
    else if (e.key === "End") j = bs.length - 1;
    else if (e.key === "Escape") {
      e.preventDefault();
      onclose();
      return;
    } else return;
    e.preventDefault();
    e.stopPropagation();
    bs[j]?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  bind:this={el}
  class="annot-pop"
  class:below
  role="toolbar"
  tabindex="-1"
  aria-label={mode === "new" ? "選んだ文字の操作" : "ハイライトの操作"}
  style:left="{left || x}px"
  style:top="{y}px"
  onkeydown={onKey}
  onmousedown={(e) => e.preventDefault()}
>
  {#if mode === "edit" && note}
    <p class="note">{note}</p>
  {/if}
  <div class="row">
    {#each HIGHLIGHT_COLORS as c (c.value)}
      <button
        class="swatch {c.value}"
        style:--sw={c.swatch}
        tabindex={c.value === HIGHLIGHT_COLORS[0].value ? 0 : -1}
        aria-label="{c.label}（{c.pattern}）{mode === 'new' ? 'で線を引く' : 'に変える'}"
        aria-pressed={mode === "edit" ? color === c.value : undefined}
        title="{c.label}（{c.pattern}）"
        onclick={() => onColor(c.value)}
      ></button>
    {/each}
    <span class="sep" aria-hidden="true"></span>
    <button class="tool" tabindex="-1" onclick={onMemo}>{mode === "edit" && note ? "メモを編集" : "メモ"}</button>
    <button class="tool" tabindex="-1" onclick={onCopy}>コピー</button>
    {#if onDelete}
      <button class="tool danger" tabindex="-1" onclick={onDelete}>削除</button>
    {/if}
  </div>
</div>

<style>
  .annot-pop {
    position: absolute;
    z-index: 6;
    transform: translate(-50%, calc(-100% - 10px));
    max-width: min(420px, calc(100% - 16px));
    padding: 6px;
    background: var(--surface);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow-2);
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    writing-mode: horizontal-tb;
  }
  .annot-pop.below {
    transform: translate(-50%, 10px);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .note {
    margin: 2px 4px 8px;
    max-height: 8em;
    overflow: auto;
    white-space: pre-wrap;
    line-height: 1.6;
  }
  .swatch {
    width: 36px;
    height: 36px;
    border: 1px solid var(--line);
    border-radius: 50%;
    background: var(--sw);
    position: relative;
  }
  /* 色に加えて線の形でも見分けられるように */
  .swatch::after {
    content: "";
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 9px;
    border-bottom: 3px solid #1a1a1c;
  }
  .swatch.sky::after {
    border-bottom-style: double;
    border-bottom-width: 5px;
  }
  .swatch.pink::after {
    border: none;
    height: 6px;
    bottom: 7px;
    background: radial-gradient(circle at 50% 100%, transparent 3px, #1a1a1c 3px 4.5px, transparent 4.5px) 0 0 / 8px 6px repeat-x;
  }
  .swatch.green::after {
    border-bottom-style: dotted;
  }
  .swatch.orange::after {
    border-bottom-style: dashed;
  }
  .swatch[aria-pressed="true"] {
    outline: 3px solid var(--color-primary);
    outline-offset: 2px;
  }
  .sep {
    width: 1px;
    align-self: stretch;
    margin: 0 4px;
    background: var(--line-soft);
  }
  .tool {
    min-height: 36px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    white-space: nowrap;
  }
  .tool:hover {
    background: var(--sky-100);
  }
  .danger {
    color: var(--error);
  }
</style>
