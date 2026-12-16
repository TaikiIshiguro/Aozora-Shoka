<!--
  モーダルダイアログ（<dialog> を使うのでフォーカスの閉じ込めと Esc での終了はブラウザが担う）。
  閉じたら returnTo（無ければ開く前の要素）へフォーカスを戻す。
-->
<script lang="ts">
  import { onMount, type Snippet } from "svelte";

  let {
    title,
    onclose,
    onsubmit,
    returnTo,
    children,
    footer,
  }: {
    title: string;
    onclose: () => void;
    onsubmit?: () => void;
    returnTo?: HTMLElement | null;
    children: Snippet;
    footer: Snippet;
  } = $props();

  let dlg: HTMLDialogElement;
  const uid = `dlg-${Math.random().toString(36).slice(2, 8)}`;

  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    dlg.showModal();
    return () => {
      if (dlg.open) dlg.close();
      const back = returnTo?.isConnected ? returnTo : prev?.isConnected ? prev : null;
      back?.focus();
    };
  });
</script>

<dialog
  bind:this={dlg}
  aria-labelledby={uid}
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      onsubmit?.();
    }}
  >
    <h2 id={uid}>{title}</h2>
    <div class="body">{@render children()}</div>
    <div class="footer">{@render footer()}</div>
  </form>
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: var(--shadow-2);
    color: var(--ink);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.4);
  }
  form {
    display: flex;
    flex-direction: column;
    padding: 24px;
    gap: 16px;
  }
  h2 {
    margin: 0;
    font-size: var(--font-size-lg);
    color: var(--color-accent);
  }
  .footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
