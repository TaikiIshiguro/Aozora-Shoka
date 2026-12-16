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

/* ---- エクスポート / インポート（仕様書 4.7） ---- */

export interface ExportResult {
  path: string;
  books: number;
  annotations: number;
}

export interface BackupContents {
  backup: Backup;
  /** zip に本文が入っている本の ID */
  booksIncluded: string[];
}

export interface Backup {
  format: "aozora-shoka-backup";
  version: number;
  app?: string;
  exportedAt: number;
  library: unknown;
  settings: unknown;
  annotations: Record<string, unknown>;
}

const today = () => {
  const d = new Date();
  return `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, "0")}${String(d.getDate()).padStart(2, "0")}`;
};

/** 保存先を選んで書き出す（キャンセル時は null） */
export async function exportBackup(includeBooks: boolean): Promise<ExportResult | null> {
  const name = `aozora-shoka-backup-${today()}.${includeBooks ? "zip" : "json"}`;
  if (!inTauri) return exportInBrowser(name);
  const { save } = await import("@tauri-apps/plugin-dialog");
  const path = await save({
    title: "書き出し先を選択",
    defaultPath: name,
    filters: [includeBooks ? { name: "zip ファイル", extensions: ["zip"] } : { name: "JSON ファイル", extensions: ["json"] }],
  });
  if (!path) return null;
  return invoke("export_backup", { path, includeBooks });
}

/** 開発用（ブラウザ）: localStorage の内容を JSON としてダウンロードする */
function exportInBrowser(name: string): ExportResult {
  const get = (k: string) => JSON.parse(localStorage.getItem(`aozora:${k}`) ?? "null");
  const annotations: Record<string, unknown> = {};
  for (let i = 0; i < localStorage.length; i++) {
    const k = localStorage.key(i)!;
    if (k.startsWith("aozora:annotations/")) annotations[k.slice("aozora:annotations/".length)] = JSON.parse(localStorage.getItem(k)!);
  }
  const data: Backup = { format: "aozora-shoka-backup", version: 1, app: "dev", exportedAt: Date.now(), library: get("library"), settings: get("settings"), annotations };
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: "application/json" }));
  a.download = name.replace(/\.zip$/, ".json");
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  return { path: a.download, books: 0, annotations: Object.keys(annotations).length };
}

/** 読み込むファイルを選んで中身を確かめる（まだ何も変えない）。キャンセル時は null */
export async function pickBackup(): Promise<{ path: string; contents: BackupContents } | null> {
  if (!inTauri) return pickBackupInBrowser();
  const { open } = await import("@tauri-apps/plugin-dialog");
  const path = await open({ title: "読み込むファイルを選択", filters: [{ name: "青空書架のエクスポート", extensions: ["json", "zip"] }] });
  if (!path || Array.isArray(path)) return null;
  return { path, contents: await invoke<BackupContents>("read_backup", { path }) };
}

function pickBackupInBrowser(): Promise<{ path: string; contents: BackupContents } | null> {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".json";
    input.onchange = async () => {
      const f = input.files?.[0];
      if (!f) return resolve(null);
      try {
        const backup = JSON.parse(await f.text()) as Backup;
        if (backup?.format !== "aozora-shoka-backup") throw new Error("青空書架のエクスポートファイルではありません");
        resolve({ path: f.name, contents: { backup, booksIncluded: [] } });
      } catch (e) {
        reject(e instanceof SyntaxError ? new Error("ファイルの形式が正しくありません") : e);
      }
    };
    input.oncancel = () => resolve(null);
    input.click();
  });
}

/** zip 内の本文を展開する（手元にある本は上書きしない） */
export const installBackupBooks = (path: string): Promise<string[]> => (inTauri ? invoke("install_backup_books", { path }) : Promise.resolve([]));
