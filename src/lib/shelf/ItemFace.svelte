<!-- 本棚に並ぶものの見た目（背表紙・面陳の表紙・札）。操作は親のボタンが受け持つ -->
<script lang="ts">
  import { readableOn, SPINE_HEIGHT, type TagStyle } from "../library.svelte";
  import { popWidth, spineWidth } from "./layout";

  type Props =
    | { kind: "spine"; title: string; chars: number; cover: string; ink: string }
    | { kind: "cover"; title: string; author: string; cover: string; ink: string }
    | { kind: "tag"; text: string; color: string; style: TagStyle };

  let p: Props = $props();

  const width = $derived(p.kind === "spine" ? spineWidth(p.chars) : 0);

  /** 背表紙のタイトルの文字サイズ: 幅と長さに合わせて縮め、それでも入らなければ「…」で省略 */
  function spineFont(title: string, w: number): number {
    const avail = SPINE_HEIGHT - 30;
    const max = Math.min(16, Math.max(11, Math.floor(w * 0.6)));
    const fit = Math.floor(avail / Math.max(1, [...title].length));
    return Math.max(10, Math.min(max, fit));
  }
</script>

{#if p.kind === "spine"}
  <span class="spine" style:--w="{width}px" style:--bg={p.cover} style:--fg={p.ink}>
    <span class="spine-title" style:font-size="{spineFont(p.title, width)}px">{p.title}</span>
  </span>
{:else if p.kind === "cover"}
  <span class="cover" style:--bg={p.cover} style:--fg={p.ink}>
    <span class="cover-title">{p.title}</span>
    <span class="cover-author">{p.author}</span>
  </span>
{:else}
  <span class="tag {p.style}" style:--bg={p.color} style:--fg={readableOn(p.color)} style:width={p.style === "pop" ? `${popWidth(p.text)}px` : undefined}>
    <span class="tag-text">{p.text}</span>
  </span>
{/if}

<style>
  .spine,
  .cover,
  .tag {
    display: flex;
    position: relative;
    color: var(--fg);
    background-color: var(--bg);
    font-family: "Yu Mincho", "YuMincho", "Hiragino Mincho ProN", serif;
  }
  .spine {
    width: var(--w);
    height: 180px;
    justify-content: center;
    padding: 15px 0;
    border-radius: 2px 2px 1px 1px;
    background-image: linear-gradient(90deg, rgb(0 0 0 / 0.2), transparent 22%, transparent 78%, rgb(0 0 0 / 0.25));
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.25);
  }
  /* 背表紙の飾り罫 */
  .spine::before,
  .spine::after {
    content: "";
    position: absolute;
    inset-inline: 3px;
    height: 2px;
    background: currentColor;
    opacity: 0.4;
  }
  .spine::before {
    top: 7px;
  }
  .spine::after {
    bottom: 7px;
  }
  .spine-title {
    writing-mode: vertical-rl;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-height: 100%;
    line-height: 1;
    font-weight: bold;
  }
  .cover {
    width: 128px;
    height: 180px;
    padding: 14px 12px;
    writing-mode: vertical-rl;
    flex-direction: column;
    gap: 6px;
    border-radius: 2px 4px 4px 2px;
    background-image: linear-gradient(90deg, rgb(0 0 0 / 0.22), transparent 8%);
    box-shadow: 2px 2px 6px rgb(0 0 0 / 0.3);
    overflow: hidden;
  }
  .cover-title {
    font-size: 18px;
    font-weight: bold;
    line-height: 1.3;
    max-inline-size: 100%;
    overflow: hidden;
  }
  .cover-author {
    margin-block-start: auto;
    text-align: end;
    font-size: 13px;
    line-height: 1.3;
    max-inline-size: 100%;
    overflow: hidden;
  }
  .tag {
    border: 1px solid rgb(0 0 0 / 0.3);
    font-family: var(--font-ui);
    font-weight: bold;
    overflow: hidden;
  }
  .tag.pop {
    max-height: 120px;
    padding: 8px 12px;
    border-radius: 6px;
    font-size: 15px;
    line-height: 1.4;
    box-shadow: 1px 2px 4px rgb(0 0 0 / 0.25);
    transform: rotate(-2deg);
    transform-origin: bottom center;
    word-break: break-all;
  }
  .tag.divider {
    width: 32px;
    height: 180px;
    padding: 10px 0;
    justify-content: center;
    border-radius: 10px 10px 1px 1px;
    font-size: 14px;
  }
  .tag.divider .tag-text {
    writing-mode: vertical-rl;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-height: 100%;
  }
</style>
