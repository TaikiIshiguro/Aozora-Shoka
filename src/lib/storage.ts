/**
 * データ保存。Tauri 上では EXE 隣接フォルダの JSON に、
 * ブラウザでの開発時は localStorage に保存する。
 */
import { invoke } from "@tauri-apps/api/core";

export const inTauri = "__TAURI_INTERNALS__" in window;

export interface DataInfo {
  root: string;
  writable: boolean;
  error: string | null;
}

export async function dataInfo(): Promise<DataInfo> {
  if (inTauri) return invoke<DataInfo>("data_info");
  return { root: "(ブラウザ: localStorage)", writable: true, error: null };
}

export async function readJson<T>(name: string): Promise<T | null> {
  if (inTauri) return invoke<T | null>("read_json", { name });
  const raw = localStorage.getItem(`aozora:${name}`);
  return raw ? (JSON.parse(raw) as T) : null;
}

export async function writeJson(name: string, value: unknown): Promise<void> {
  if (inTauri) return invoke("write_json", { name, value });
  localStorage.setItem(`aozora:${name}`, JSON.stringify(value));
}

const pending = new Map<string, { timer: number; value: unknown }>();

/** 連続する書き込みをまとめる（ディスク I/O 削減） */
export function writeJsonDebounced(name: string, value: unknown, ms = 600): void {
  const prev = pending.get(name);
  if (prev) clearTimeout(prev.timer);
  const timer = window.setTimeout(() => {
    pending.delete(name);
    writeJson(name, value).catch((e) => console.error(`保存に失敗: ${name}`, e));
  }, ms);
  pending.set(name, { timer, value });
}

/** 保留中の書き込みを即座に実行する（終了時など） */
export function flushWrites(): Promise<unknown> {
  const jobs = [...pending.entries()].map(([name, { timer, value }]) => {
    clearTimeout(timer);
    return writeJson(name, value);
  });
  pending.clear();
  return Promise.all(jobs);
}

/** 保留中の書き込みを取り消す（削除したデータを書き戻さないため） */
export function cancelWrite(name: string): void {
  const p = pending.get(name);
  if (p) clearTimeout(p.timer);
  pending.delete(name);
}
