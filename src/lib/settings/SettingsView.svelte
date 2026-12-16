<!-- 設定画面: 読書表示の既定値・データ -->
<script lang="ts">
  import { onMount } from "svelte";
  import SettingsForm from "../reader/SettingsForm.svelte";
  import { DEFAULT_SETTINGS } from "../reader/settings";
  import { loadPrefs, prefs, savePrefs } from "../prefs.svelte";
  import type { DataInfo } from "../storage";

  let { info }: { info: DataInfo | null } = $props();

  onMount(() => {
    loadPrefs();
  });

  $effect(() => {
    JSON.stringify(prefs.data.reader);
    if (prefs.loaded) savePrefs();
  });
</script>

<section class="settings" aria-labelledby="settings-h">
  <h1 id="settings-h">設定</h1>

  <section aria-labelledby="reader-defaults-h">
    <h2 id="reader-defaults-h">読書表示の既定値</h2>
    <p class="muted">本ごとに設定を変えていない項目には、ここでの設定が使われます。</p>
    {#if prefs.loaded}
      <div class="card">
        <SettingsForm bind:settings={prefs.data.reader} idPrefix="defaults" />
        <button class="btn reset" onclick={() => (prefs.data.reader = { ...DEFAULT_SETTINGS })}>初期設定に戻す</button>
      </div>
    {/if}
  </section>

  <section aria-labelledby="data-h">
    <h2 id="data-h">データ</h2>
    {#if info}
      <p>保存先: <code>{info.root}</code></p>
      {#if !info.writable}
        <p class="error" role="alert">このフォルダに書き込めません（{info.error}）。EXE を書き込み可能な場所へ移動してください。</p>
      {/if}
    {/if}
    <p class="muted">エクスポート・インポートはフェーズ5で追加します。</p>
  </section>
</section>

<style>
  .settings {
    height: 100%;
    overflow: auto;
    padding: 24px 32px 48px;
    max-width: 760px;
  }
  h1 {
    margin: 0 0 16px;
    font-size: 24px;
    color: var(--color-accent);
  }
  h2 {
    font-size: var(--font-size-lg);
    margin: 24px 0 4px;
  }
  .muted {
    color: var(--ink-muted);
    font-size: var(--font-size-sm);
  }
  .card {
    padding: 16px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius);
  }
  .reset {
    margin-top: 12px;
  }
  .error {
    color: var(--error);
  }
</style>
