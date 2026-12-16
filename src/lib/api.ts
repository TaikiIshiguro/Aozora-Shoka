/**
 * Rust 側コマンドの型付きラッパー。
 * ブラウザでの開発時（Tauri 外）は public/dev-books/ の変換済みファイルで代用する。
 */
import { invoke } from "@tauri-apps/api/core";
import { inTauri } from "./storage";

export interface Person {
  id: string;
  name: string;
  role: string;
}

export interface Work {
  id: string;
  title: string;
  titleYomi: string;
  subtitle: string;
  kana: string;
  ndc: string;
  copyright: boolean;
  cardUrl: string;
  textUrl: string;
  htmlUrl: string;
  persons: Person[];
}

export interface CatalogStatus {
  loaded: boolean;
  count: number;
  updated: number | null;
}

export interface BookMeta {
  id: string;
  workId: string | null;
  title: string;
  subtitle: string;
  author: string;
  translator: string;
  charCount: number;
  kana: string;
  cardUrl: string;
  format: string;
  importedAt: number;
  /** 書架内検索用の読み（正規化済み。作品リストに無い本は空） */
  yomi?: string;
}

export interface ImportResult {
  path: string;
  meta: BookMeta | null;
  error: string | null;
}

export interface ImportSummary {
  results: ImportResult[];
  catalog: CatalogStatus | null;
}

export interface ImportProgress {
  done: number;
  total: number;
  name: string;
}

const notInBrowser = () => Promise.reject(new Error("この機能はアプリ版でのみ使えます"));

export const catalogStatus = (): Promise<CatalogStatus> =>
  inTauri ? invoke("catalog_status") : Promise.resolve({ loaded: false, count: 0, updated: null });

export const catalogUpdate = (): Promise<CatalogStatus> => (inTauri ? invoke("catalog_update") : notInBrowser());

export const catalogSearch = (query: string, kana = "", personId = "", limit = 300): Promise<{ total: number; works: Work[] }> =>
  inTauri ? invoke("catalog_search", { query, kana, personId, limit }) : Promise.resolve({ total: 0, works: [] });

export const downloadWork = (workId: string): Promise<BookMeta> => (inTauri ? invoke("download_work", { workId }) : notInBrowser());

export const importPaths = (paths: string[]): Promise<ImportSummary> => (inTauri ? invoke("import_paths", { paths }) : notInBrowser());

export async function readBook(id: string): Promise<string> {
  if (inTauri) return invoke("read_book", { id });
  const r = await fetch(`/dev-books/${id}.html`);
  if (!r.ok) throw new Error("本文が見つかりません");
  return r.text();
}

export async function listBooks(): Promise<BookMeta[]> {
  if (inTauri) return invoke("list_books");
  const r = await fetch("/dev-books/index.json");
  if (!r.ok) return [];
  const items = (await r.json()) as Partial<BookMeta>[];
  return items.map((b) => ({
    workId: null,
    subtitle: "",
    translator: "",
    kana: "",
    cardUrl: "",
    format: "xhtml",
    importedAt: 0,
    ...b,
  })) as BookMeta[];
}

/** 本を削除する（本文・原本・読書データ） */
export async function deleteBook(id: string): Promise<void> {
  if (inTauri) return invoke("delete_book", { id });
  localStorage.removeItem(`aozora:annotations/${id}`);
}

export async function onImportProgress(cb: (p: ImportProgress) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<ImportProgress>("import-progress", (e) => cb(e.payload));
}

/** ファイル選択ダイアログ */
export async function pickFiles(folder: boolean): Promise<string[]> {
  if (!inTauri) return notInBrowser();
  const { open } = await import("@tauri-apps/plugin-dialog");
  const r = await open(
    folder
      ? { directory: true, multiple: true, title: "取り込むフォルダを選択" }
      : {
          multiple: true,
          title: "取り込むファイルを選択",
          filters: [{ name: "青空文庫のファイル", extensions: ["zip", "txt", "html", "htm", "xhtml", "csv"] }],
        },
  );
  if (!r) return [];
  return Array.isArray(r) ? r : [r];
}

/** ウィンドウへのファイルのドラッグ&ドロップ */
export async function onFileDrop(cb: (paths: string[]) => void, hover: (on: boolean) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    if (p.type === "enter" || p.type === "over") hover(true);
    else if (p.type === "leave") hover(false);
    else if (p.type === "drop") {
      hover(false);
      if (p.paths.length) cb(p.paths);
    }
  });
}

export interface FontInfo {
  name: string;
  family: string;
}

let fontsPromise: Promise<FontInfo[]> | null = null;

/** 端末の日本語フォント一覧（一度だけ取得） */
export function listFonts(): Promise<FontInfo[]> {
  fontsPromise ??= inTauri
    ? invoke<FontInfo[]>("list_fonts").catch(() => [])
    : Promise.resolve([
        { name: "游明朝", family: "Yu Mincho" },
        { name: "游ゴシック", family: "Yu Gothic" },
        { name: "BIZ UD明朝", family: "BIZ UDMincho" },
        { name: "BIZ UDゴシック", family: "BIZ UDGothic" },
        { name: "ＭＳ 明朝", family: "MS Mincho" },
      ]);
  return fontsPromise;
}
