<!-- 読書表示の設定項目（読書画面のパネルと設定画面で共用） -->
<script lang="ts">
  import { onMount } from "svelte";
  import { listFonts, type FontInfo } from "../api";
  import { contrastRatio } from "./contrast";
  import { DEFAULT_SETTINGS, PAPERS, type ReaderSettings } from "./settings";

  let { settings = $bindable(), idPrefix, current = "" }: { settings: ReaderSettings; idPrefix: string; current?: string } = $props();

  let fonts = $state<FontInfo[]>([]);
  onMount(() => {
    listFonts().then((f) => (fonts = f));
  });

  const fontValue = (f: FontInfo) => `"${f.family}", serif`;
  const ratio = $derived(settings.paper === "custom" ? contrastRatio(settings.customPaper, settings.customInk) : 21);
</script>

<div class="wrap">
<div class="form">
  <fieldset>
    <legend>読む向き</legend>
    <label><input type="radio" bind:group={settings.writing} value="vertical" /> 縦書き</label>
    <label><input type="radio" bind:group={settings.writing} value="horizontal" /> 横書き</label>
  </fieldset>
  {#if settings.writing === "vertical"}
    <fieldset>
      <legend>縦書き時の英数字</legend>
      <label><input type="radio" bind:group={settings.alnum} value="mixed" /> 全角は正立・半角は横倒し</label>
      <label><input type="radio" bind:group={settings.alnum} value="tcy" /> 2桁以下の数字を縦中横</label>
      <label><input type="radio" bind:group={settings.alnum} value="sideways" /> すべて横倒し</label>
    </fieldset>
  {/if}
  <fieldset>
    <legend>ページ設定</legend>
    <label><input type="radio" bind:group={settings.pageMode} value="full" /> 全画面に文字表示</label>
    <label><input type="radio" bind:group={settings.pageMode} value="single" /> 書籍風（単ページ）</label>
    <label><input type="radio" bind:group={settings.pageMode} value="spread" /> 書籍風（見開き）</label>
  </fieldset>
  <fieldset>
    <legend>ページめくり効果</legend>
    <label><input type="radio" bind:group={settings.animation} value="none" /> なし</label>
    <label><input type="radio" bind:group={settings.animation} value="slide" /> スライド</label>
    <label><input type="radio" bind:group={settings.animation} value="curl" disabled={settings.pageMode === "full"} /> めくり（書籍風のみ）</label>
  </fieldset>
  <label class="field">
    <span>フォント</span>
    <select bind:value={settings.fontFamily}>
      <option value={DEFAULT_SETTINGS.fontFamily}>既定（游明朝）</option>
      {#each fonts as f (f.family)}
        <option value={fontValue(f)} style:font-family={fontValue(f)}>{f.name}</option>
      {/each}
    </select>
  </label>
  <label class="range" for="{idPrefix}-fs">
    文字サイズ {settings.fontSize}px
    <input id="{idPrefix}-fs" type="range" min="12" max="40" step="1" bind:value={settings.fontSize} />
  </label>
  <label class="range" for="{idPrefix}-lh">
    行間 {settings.lineHeight.toFixed(1)}
    <input id="{idPrefix}-lh" type="range" min="1.4" max="2.4" step="0.1" bind:value={settings.lineHeight} />
  </label>
  <label class="range" for="{idPrefix}-cpl">
    一行の文字数 {settings.charsPerLine === 0 ? "自動" : `${settings.charsPerLine}字`}{current ? `（現在 ${current}）` : ""}
    <input id="{idPrefix}-cpl" type="range" min="0" max="60" step="1" bind:value={settings.charsPerLine} />
  </label>
  <label class="check"><input type="checkbox" bind:checked={settings.ruby} /> 振り仮名を表示</label>
  <fieldset>
    <legend>紙の色</legend>
    {#each Object.entries(PAPERS) as [key, p] (key)}
      <label><input type="radio" bind:group={settings.paper} value={key} /> {p.label}</label>
    {/each}
    <label><input type="radio" bind:group={settings.paper} value="custom" /> 任意の色</label>
    {#if settings.paper === "custom"}
      <div class="colors">
        <label>紙 <input type="color" bind:value={settings.customPaper} /></label>
        <label>文字 <input type="color" bind:value={settings.customInk} /></label>
      </div>
      {#if ratio < 4.5}
        <p class="warn" role="alert">文字と紙のコントラストが低く、読みにくい可能性があります（{ratio.toFixed(1)}:1。4.5:1 以上を推奨）。</p>
      {/if}
    {/if}
  </fieldset>
</div>
</div>

<style>
  .wrap {
    container-type: inline-size;
  }
  .form {
    display: grid;
    gap: 12px;
    font-size: var(--font-size-sm);
  }
  /* 設定画面のように広いときは2列に並べる（読書画面の狭いパネルでは1列） */
  @container (min-width: 720px) {
    .form {
      grid-template-columns: 1fr 1fr;
      gap: 16px 40px;
    }
  }
  fieldset {
    border: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
  }
  legend,
  .field span {
    font-weight: bold;
    margin-bottom: 2px;
  }
  label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 32px;
  }
  .field,
  .range {
    display: grid;
  }
  select {
    min-height: 40px;
    font: inherit;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--surface);
  }
  input[type="range"] {
    width: 100%;
    accent-color: var(--color-primary);
  }
  .colors {
    display: flex;
    gap: 14px;
    width: 100%;
  }
  .warn {
    margin: 4px 0 0;
    color: var(--error);
  }
</style>
