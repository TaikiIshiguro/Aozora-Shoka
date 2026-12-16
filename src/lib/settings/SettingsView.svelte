<!-- 設定画面: 読書表示の既定値・データ -->
<script lang="ts">
  import { onMount } from "svelte";
  import SettingsForm from "../reader/SettingsForm.svelte";
  import { DEFAULT_SETTINGS } from "../reader/settings";
  import { loadPrefs, prefs, savePrefs } from "../prefs.svelte";
  import { flushWrites, type DataInfo } from "../storage";
  import { exportBackup, pickBackup, type BackupContents } from "../api";
  import { applyBackup, summarize, type BackupSummary, type ImportMode } from "../backup.svelte";
  import Modal from "../shelf/Modal.svelte";

  let {
    info,
    openBooks = 0,
    onBeforeImport = () => {},
  }: { info: DataInfo | null; openBooks?: number; onBeforeImport?: () => void } = $props();

  /* ---- エクスポート / インポート ---- */
  let includeBooks = $state(false);
  let busy = $state(false);
  let message = $state("");
  let error = $state("");
  // 中身は大きくなりうるので、深い $state にしない
  let pending = $state.raw<{ path: string; contents: BackupContents; summary: BackupSummary } | null>(null);
  let mode = $state<ImportMode>("merge");
  let importBtn: HTMLButtonElement | undefined = $state();

  async function doExport() {
    busy = true;
    message = error = "";
    try {
      await flushWrites();
      const r = await exportBackup(includeBooks);
      if (r) message = `書き出しました（読書データ ${r.annotations}冊分${includeBooks ? `、本文 ${r.books}冊` : ""}）: ${r.path}`;
    } catch (e) {
      error = `書き出せませんでした: ${e}`;
    } finally {
      busy = false;
    }
  }

  async function chooseImport() {
    message = error = "";
    try {
      const r = await pickBackup();
      if (!r) return;
      pending = { ...r, summary: summarize(r.contents) };
      mode = "merge";
    } catch (e) {
      error = `読み込めませんでした: ${e instanceof Error ? e.message : e}`;
    }
  }

  async function doImport() {
    if (!pending) return;
    const p = pending;
    pending = null;
    busy = true;
    try {
      onBeforeImport();
      const r = await applyBackup(p.path, p.contents, mode);
      const parts = [`${mode === "merge" ? "統合" : "置き換え"}しました`];
      if (r.installed) parts.push(`本文を ${r.installed}冊 取り込みました`);
      if (p.summary.withoutText) parts.push(`本文が手元に無い ${p.summary.withoutText}冊は、書架で薄く表示しています（押すとダウンロードできます）`);
      message = parts.join("。") + "。";
    } catch (e) {
      error = `読み込めませんでした: ${e instanceof Error ? e.message : e}`;
    } finally {
      busy = false;
    }
  }

  const dateText = (ms: number) => (ms ? new Date(ms).toLocaleString("ja-JP") : "不明");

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

    <h3>書き出す（エクスポート）</h3>
    <p class="muted">書架・本棚・本の色・札・しおり・ハイライト・メモ・設定を1つのファイルにまとめます。別の端末で読み込めます。</p>
    <label class="check"><input type="checkbox" bind:checked={includeBooks} /> 本文も含める（zip ファイル。ネットにつながらない端末へ移すとき）</label>
    <button class="btn btn-primary" onclick={doExport} disabled={busy}>書き出す…</button>

    <h3>読み込む（インポート）</h3>
    <p class="muted">書き出したファイル（.json / .zip）を読み込みます。読み込む前に内容を確かめられます。</p>
    <button class="btn" bind:this={importBtn} onclick={chooseImport} disabled={busy}>読み込む…</button>

    <div aria-live="polite">
      {#if busy}<p>処理しています…</p>{/if}
      {#if message}<p class="ok">{message}</p>{/if}
    </div>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>

  <section aria-labelledby="about-h">
    <h2 id="about-h">このアプリについて</h2>
    <p>青空書架 バージョン {__APP_VERSION__}</p>
    <p class="muted">
      青空文庫で公開されている作品を読むための、個人による非公式のアプリです。作品のデータは青空文庫（https://www.aozora.gr.jp/）から取得します。青空文庫のサーバに負担をかけないよう、取得は1秒に1回までに制限しています。作品の利用条件は、各作品の図書カードと青空文庫の「収録ファイルの取り扱い規準」に従ってください。
    </p>
    <details>
      <summary>使用しているオープンソースソフトウェア</summary>
      <ul class="oss">
        <li>Tauri（MIT / Apache-2.0）</li>
        <li>Svelte（MIT）</li>
        <li>Vite（MIT）</li>
        <li>Rust の各ライブラリ: serde・serde_json（MIT / Apache-2.0）、tokio（MIT）、reqwest（MIT / Apache-2.0）、encoding_rs（MIT / Apache-2.0）、csv（MIT / Unlicense）、scraper（ISC）、zip（MIT）、base64（MIT / Apache-2.0）、regex-lite（MIT / Apache-2.0）、windows（MIT / Apache-2.0）</li>
        <li>外字の変換表は JIS X 0213:2004 の対応（Python の euc_jis_2004 コーデックから生成）を使っています。</li>
      </ul>
    </details>
  </section>
</section>

{#if pending}
  {@const sm = pending.summary}
  <Modal title="読み込む内容の確認" returnTo={importBtn} onclose={() => (pending = null)} onsubmit={doImport}>
    <dl class="summary">
      <dt>書き出した日時</dt><dd>{dateText(sm.exportedAt)}</dd>
      <dt>本棚</dt><dd>{sm.shelves}個</dd>
      <dt>本</dt><dd>{sm.books}冊{sm.textIncluded ? `（うち ${sm.textIncluded}冊は本文も入っています）` : ""}</dd>
      <dt>しおり</dt><dd>{sm.bookmarks}件</dd>
      <dt>ハイライト・メモ</dt><dd>{sm.highlights}件</dd>
    </dl>
    {#if sm.withoutText}
      <p class="muted">{sm.withoutText}冊は本文が入っておらず、この端末にもありません。読み込み後に書架で薄く表示し、押すとダウンロードできます。</p>
    {/if}
    <fieldset class="modes">
      <legend>読み込み方</legend>
      <label>
        <input type="radio" bind:group={mode} value="merge" />
        <span><strong>統合する</strong><br />今の書架にファイルの内容を足します。同じしおり・ハイライトは新しい方を残します。</span>
      </label>
      <label>
        <input type="radio" bind:group={mode} value="replace" />
        <span><strong>置き換える</strong><br />書架・設定・読書データを、ファイルを書き出したときの状態にします。今のしおり・ハイライト・メモは消えます（本文は消えません）。</span>
      </label>
    </fieldset>
    {#if openBooks}<p class="muted">開いている本のタブ（{openBooks}個）は閉じます。</p>{/if}
    {#snippet footer()}
      <button type="button" class="btn" onclick={() => (pending = null)}>キャンセル</button>
      <button type="submit" class="btn {mode === 'replace' ? 'btn-danger' : 'btn-primary'}">{mode === "replace" ? "置き換える" : "統合する"}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .oss {
    font-size: var(--font-size-sm);
  }
  h3 {
    font-size: var(--font-size-md);
    margin: 20px 0 4px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
  }
  .ok {
    color: #1d6b2f;
  }
  .summary {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 16px;
    margin: 0;
  }
  .summary dt {
    font-weight: bold;
    color: var(--ink-muted);
  }
  .summary dd {
    margin: 0;
  }
  .modes {
    border: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .modes legend {
    font-weight: bold;
    margin-bottom: 4px;
  }
  .modes label {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius);
  }
  .modes label:has(input:checked) {
    border-color: var(--color-primary);
    background: var(--sky-50);
  }
  .modes input {
    margin-top: 6px;
  }
  .settings {
    height: 100%;
    overflow: auto;
    padding: 24px 32px 48px;
  }
  /* スクロールは画面いっぱい、中身は読みやすい幅まで */
  .settings > :global(*) {
    max-width: 1080px;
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
