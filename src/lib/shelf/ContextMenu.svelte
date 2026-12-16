<!--
  右クリックメニュー（WAI-ARIA の menu パターン）。
  上下キー・Home/End で移動、Enter/Space で実行、Esc/Tab/外側クリックで閉じる。
-->
<script lang="ts" module>
  export type MenuEntry = { label: string; onselect: () => void; danger?: boolean; disabled?: boolean } | "sep";
</script>

<script lang="ts">
  import { onMount } from "svelte";

  let {
    x,
    y,
    label,
    items,
    returnTo,
    onclose,
  }: { x: number; y: number; label: string; items: MenuEntry[]; returnTo?: HTMLElement | null; onclose: () => void } = $props();

  let el: HTMLDivElement;
  let pos = $state({ left: 0, top: 0 });

  const buttons = () => [...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];

  onMount(() => {
    const r = el.getBoundingClientRect();
    pos = {
      left: Math.max(4, Math.min(x, innerWidth - r.width - 4)),
      top: Math.max(4, Math.min(y, innerHeight - r.height - 4)),
    };
    buttons()[0]?.focus();
    const outside = (e: PointerEvent) => {
      if (!el.contains(e.target as Node)) close(false);
    };
    const t = setTimeout(() => window.addEventListener("pointerdown", outside, true));
    return () => {
      clearTimeout(t);
      window.removeEventListener("pointerdown", outside, true);
    };
  });

  function close(refocus = true) {
    if (refocus && returnTo?.isConnected) returnTo.focus();
    onclose();
  }

  function onKey(e: KeyboardEvent) {
    const bs = buttons();
    const i = bs.indexOf(document.activeElement as HTMLButtonElement);
    let j = -1;
    if (e.key === "ArrowDown") j = (i + 1) % bs.length;
    else if (e.key === "ArrowUp") j = (i - 1 + bs.length) % bs.length;
    else if (e.key === "Home") j = 0;
    else if (e.key === "End") j = bs.length - 1;
    else if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (j >= 0) {
      e.preventDefault();
      bs[j].focus();
    }
  }

  function pick(item: Exclude<MenuEntry, "sep">) {
    close();
    item.onselect();
  }
</script>

<div bind:this={el} class="menu" role="menu" aria-label={label} tabindex="-1" style:left="{pos.left}px" style:top="{pos.top}px" onkeydown={onKey}>
  {#each items as item, i (i)}
    {#if item === "sep"}
      <div class="sep" role="separator"></div>
    {:else}
      <button role="menuitem" tabindex="-1" class:danger={item.danger} disabled={item.disabled} onclick={() => pick(item)}>{item.label}</button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 50;
    min-width: 220px;
    padding: 6px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow-2);
    display: flex;
    flex-direction: column;
  }
  button {
    min-height: 40px;
    padding: 0 14px;
    text-align: start;
    border: none;
    border-radius: 6px;
    background: transparent;
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--sky-100);
  }
  button:disabled {
    color: var(--ink-muted);
    cursor: default;
  }
  .danger {
    color: var(--error);
  }
  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--line-soft);
  }
</style>
