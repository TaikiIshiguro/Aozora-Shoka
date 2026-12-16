/**
 * アプリ全体の設定（settings.json）。読書表示の既定値など。
 */
import { DEFAULT_SETTINGS, type ReaderSettings } from "./reader/settings";
import { readJson, writeJson, writeJsonDebounced } from "./storage";

export interface Prefs {
  version: 1;
  /** 読書表示の既定値（本ごとの設定がない項目に使う） */
  reader: ReaderSettings;
}

export const prefs = $state<{ data: Prefs; loaded: boolean }>({
  data: { version: 1, reader: { ...DEFAULT_SETTINGS } },
  loaded: false,
});

let loading: Promise<void> | null = null;

function fromRaw(raw: Record<string, unknown> | null): Prefs {
  // フェーズ0〜1 の形式（ReaderSettings をそのまま保存）からの移行
  const reader = raw && "reader" in raw ? (raw.reader as Partial<ReaderSettings>) : (raw as Partial<ReaderSettings> | null);
  return { version: 1, reader: { ...DEFAULT_SETTINGS, ...(reader ?? {}) } };
}

export function loadPrefs(): Promise<void> {
  loading ??= readJson<Record<string, unknown>>("settings").then((raw) => {
    prefs.data = fromRaw(raw);
    prefs.loaded = true;
  });
  return loading;
}

/** 読み込んだ設定で置き換えて保存する（インポート用） */
export async function replacePrefs(raw: unknown): Promise<void> {
  await loadPrefs();
  prefs.data = fromRaw(raw && typeof raw === "object" ? (raw as Record<string, unknown>) : null);
  await writeJson("settings", $state.snapshot(prefs.data));
}

export function savePrefs(): void {
  writeJsonDebounced("settings", $state.snapshot(prefs.data));
}

/** 既定値との差分だけを取り出す */
export function diffFromDefaults(s: ReaderSettings): Partial<ReaderSettings> {
  const d = prefs.data.reader;
  const out: Partial<ReaderSettings> = {};
  for (const k of Object.keys(s) as (keyof ReaderSettings)[]) {
    if (s[k] !== d[k]) (out as Record<string, unknown>)[k] = s[k];
  }
  return out;
}
