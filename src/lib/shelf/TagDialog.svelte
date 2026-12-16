<!-- 札（ポップ・仕切り板）の作成と編集 -->
<script lang="ts">
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import ItemFace from "./ItemFace.svelte";
  import { TAG_COLORS, type TagItem, type TagStyle } from "../library.svelte";

  let {
    tag,
    returnTo,
    onsave,
    onclose,
  }: {
    tag?: TagItem;
    returnTo?: HTMLElement | null;
    onsave: (v: { text: string; color: string; style: TagStyle }) => void;
    onclose: () => void;
  } = $props();

  // 開いた時点の内容から編集する
  const init = untrack(() => tag);
  let text = $state(init?.text ?? "");
  let color = $state(init?.color ?? TAG_COLORS[0].value);
  let style = $state<TagStyle>(init?.style ?? "pop");
  let error = $state("");

  function submit() {
    if (!text.trim()) {
      error = "札の文字を入力してください。";
      return;
    }
    onsave({ text: text.trim(), color, style });
    onclose();
  }
</script>

<Modal title={tag ? "札を編集" : "札を追加"} {returnTo} {onclose} onsubmit={submit}>
  <div class="preview" aria-hidden="true">
    <ItemFace kind="tag" text={text || "札"} {color} {style} />
  </div>

  <label class="field">
    札の文字（40字まで）
    <input
      type="text"
      bind:value={text}
      maxlength="40"
      required
      aria-invalid={!!error}
      aria-describedby={error ? "tag-err" : undefined}
      oninput={() => (error = "")}
    />
  </label>
  {#if error}<p id="tag-err" class="err">{error}</p>{/if}

  <fieldset>
    <legend>形</legend>
    <label><input type="radio" bind:group={style} value="pop" /> ポップ（横書きの立て札）</label>
    <label><input type="radio" bind:group={style} value="divider" /> 仕切り板（縦書き）</label>
  </fieldset>

  <fieldset>
    <legend>色</legend>
    <div class="swatches">
      {#each TAG_COLORS as c (c.value)}
        <label class="swatch" style:background={c.value}>
          <input type="radio" class="visually-hidden" bind:group={color} value={c.value} />
          <span class="visually-hidden">{c.label}</span>
        </label>
      {/each}
      <label class="custom">その他の色 <input type="color" bind:value={color} /></label>
    </div>
  </fieldset>

  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>キャンセル</button>
    <button type="submit" class="btn btn-primary">{tag ? "保存" : "追加"}</button>
  {/snippet}
</Modal>

<style>
  .preview {
    display: flex;
    justify-content: center;
    align-items: flex-end;
    min-height: 200px;
    padding: 10px;
    background: var(--wood-100);
    border-radius: var(--radius);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-weight: bold;
  }
  .field input {
    min-height: 44px;
    padding: 0 12px;
    font: inherit;
    font-weight: normal;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .err {
    margin: 0;
    color: var(--error);
  }
  fieldset {
    border: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  legend {
    font-weight: bold;
    margin-bottom: 4px;
  }
  fieldset > label {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .swatch {
    width: 44px;
    height: 44px;
    border: 1px solid var(--line);
    border-radius: 6px;
    cursor: pointer;
  }
  .swatch:has(input:checked) {
    outline: 3px solid var(--color-primary);
    outline-offset: 2px;
  }
  .swatch:has(input:focus-visible) {
    outline: 3px solid var(--ink);
    box-shadow: 0 0 0 5px #ffd43d;
  }
  .custom {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-inline-start: 8px;
  }
  input[type="color"] {
    width: 56px;
    height: 44px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--surface);
  }
</style>
