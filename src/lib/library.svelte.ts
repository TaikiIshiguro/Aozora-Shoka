/**
 * 書架データ（library.json）。仕様書 3.2 の構造。
 * 本は必ずどれか1つの本棚に1回だけ並ぶ。本棚は3段で、本と札は段と横位置を持つ（shelf/layout.ts）。
 * items の配列順は読む順（上の段から、左から）に保つ。
 */
import type { BookMeta } from "./api";
import { deleteBook, listBooks } from "./api";
import { forgetAnnotations } from "./annotations.svelte";
import { contrastRatio } from "./reader/contrast";
import { cancelWrite, readJson, writeJson, writeJsonDebounced } from "./storage";
import { appendPos, cascade, keyOf, layoutMissing, nudge, overflows, placeAt, sortItems } from "./shelf/layout";
export { spineWidth } from "./shelf/layout";

export interface BookEntry {
  bookId: string;
  title: string;
  author: string;
  charCount: number;
  coverColor?: string;
  titleColor?: string;
  cardUrl?: string;
  /** 題名・著者の読み（書架内検索用） */
  yomi?: string;
  /** 青空文庫の作品ID（手元に本文が無いときの再ダウンロード用） */
  workId?: string;
  addedAt: number;
}

export type TagStyle = "pop" | "divider";

export interface TagItem {
  kind: "tag";
  id: string;
  text: string;
  color: string;
  style: TagStyle;
  /** 段（0〜2）と、段の左端からの位置（px） */
  row?: number;
  x?: number;
}

export interface BookItem {
  kind: "book";
  bookId: string;
  faceOut: boolean;
  row?: number;
  x?: number;
}

export type ShelfItem = BookItem | TagItem;

export interface Shelf {
  id: string;
  name: string;
  items: ShelfItem[];
}

export interface Library {
  version: 1;
  shelves: Shelf[];
  books: Record<string, BookEntry>;
  /** 選択中の本棚（新しく取り込んだ本もここに並べる） */
  current?: string;
}

function emptyLibrary(): Library {
  return { version: 1, shelves: [{ id: "default", name: "本棚", items: [] }], books: {}, current: "default" };
}

export const library = $state<{ data: Library; loaded: boolean; missing: Record<string, true> }>({
  data: emptyLibrary(),
  loaded: false,
  /** 書架にあるが本文が手元に無い本（別の端末から読み込んだ書架など）。保存しない */
  missing: {},
});

function save() {
  writeJsonDebounced("library", $state.snapshot(library.data));
}

const newId = (p: string) => `${p}-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

export async function loadLibrary(): Promise<void> {
  const saved = await readJson<Library>("library");
  library.data = saved ?? emptyLibrary();
  const d = library.data;
  let changed = !saved;
  if (!d.shelves.length) {
    d.shelves.push({ id: "default", name: "本棚", items: [] });
    changed = true;
  }
  // 書架に無い本・存在しない本の掃除（library.json の消失や手動削除への備え）
  const metas = await listBooks().catch(() => null);
  if (metas) {
    for (const m of metas) {
      if (!d.books[m.id] || !shelfOf(m.id) || (m.yomi && !d.books[m.id].yomi)) {
        addBookEntry(m, false);
        changed = true;
      }
    }
    // 本文が手元に無い本は消さずに「未取得」として残す（クリックでダウンロード）
    const ids = new Set(metas.map((m) => m.id));
    const missing: Record<string, true> = {};
    for (const id of Object.keys(d.books)) if (!ids.has(id)) missing[id] = true;
    library.missing = missing;
    // どの本棚にも並んでいない未取得の本は最初の本棚へ
    for (const id of Object.keys(missing)) {
      if (!shelfOf(id)) {
        d.shelves[0].items.push({ kind: "book", bookId: id, faceOut: false });
        changed = true;
      }
    }
  }
  // 位置を持たない本・札（以前の形式や、読み込んだデータ）を並べる
  for (const sh of d.shelves) if (layoutMissing(sh, d.books)) changed = true;
  library.loaded = true;
  if (changed) save();
}

export function currentShelf(): Shelf {
  const d = library.data;
  return d.shelves.find((s) => s.id === d.current) ?? d.shelves[0];
}

export function selectShelf(id: string): void {
  library.data.current = id;
  save();
}

export function shelfOf(bookId: string): Shelf | undefined {
  return library.data.shelves.find((s) => s.items.some((i) => i.kind === "book" && i.bookId === bookId));
}

function addBookEntry(meta: BookMeta, persist = true) {
  const d = library.data;
  const prev = d.books[meta.id];
  d.books[meta.id] = {
    ...prev,
    bookId: meta.id,
    title: meta.subtitle ? `${meta.title}　${meta.subtitle}` : meta.title,
    author: meta.author,
    charCount: meta.charCount,
    cardUrl: meta.cardUrl || prev?.cardUrl,
    workId: meta.workId ?? prev?.workId,
    yomi: meta.yomi || prev?.yomi,
    addedAt: prev?.addedAt ?? (meta.importedAt || Date.now()),
  };
  delete library.missing[meta.id];
  if (!shelfOf(meta.id)) appendItem(currentShelf(), { kind: "book", bookId: meta.id, faceOut: false });
  if (persist) save();
}

export function addBooks(metas: BookMeta[]): void {
  for (const m of metas) addBookEntry(m, false);
  save();
}

export function hasBook(id: string): boolean {
  return !!library.data.books[id] && !library.missing[id];
}

/** 未取得の本をダウンロードするときの作品ID（分からなければ null） */
export function workIdOf(bookId: string): string | null {
  const b = library.data.books[bookId];
  if (b?.workId) return b.workId;
  return /^\d{6}$/.test(bookId) ? bookId : null;
}

/** 未取得の本をダウンロードした結果、本のIDが変わった場合に付け替える（並び位置・色は引き継ぐ） */
export function rebindBook(oldId: string, meta: BookMeta): void {
  const d = library.data;
  const old = d.books[oldId];
  if (!old || oldId === meta.id) return addBooks([meta]);
  for (const s of d.shelves) for (const i of s.items) if (i.kind === "book" && i.bookId === oldId) i.bookId = meta.id;
  delete d.books[oldId];
  delete library.missing[oldId];
  d.books[meta.id] = { ...old, bookId: meta.id };
  addBooks([meta]);
}

/** 読み込んだ書架データで置き換えて保存する（インポート用） */
export async function replaceLibrary(data: Library): Promise<void> {
  library.data = data;
  await writeJson("library", $state.snapshot(library.data));
}

/** 本棚の空いている所（収まる最初の段の右端）に並べる */
function appendItem(shelf: Shelf, item: ShelfItem) {
  const p = appendPos(shelf, item, library.data.books);
  item.row = p.row;
  item.x = p.x;
  shelf.items.push(item);
  sortItems(shelf);
}

/* ---- 本棚 ---- */

export function addShelf(name: string): string {
  const id = newId("shelf");
  library.data.shelves.push({ id, name: name.trim() || "新しい本棚", items: [] });
  library.data.current = id;
  save();
  return id;
}

export function renameShelf(id: string, name: string): void {
  const s = library.data.shelves.find((s) => s.id === id);
  if (!s || !name.trim()) return;
  s.name = name.trim();
  save();
}

/** 本棚を削除する。並んでいた本は moveTo の本棚の末尾へ移す（札は削除） */
export function deleteShelf(id: string, moveTo: string): void {
  const d = library.data;
  const i = d.shelves.findIndex((s) => s.id === id);
  const dest = d.shelves.find((s) => s.id === moveTo);
  if (i < 0 || !dest || dest.id === id || d.shelves.length < 2) return;
  for (const b of d.shelves[i].items.filter((x) => x.kind === "book")) appendItem(dest, { ...b, row: undefined, x: undefined });
  d.shelves.splice(i, 1);
  if (d.current === id) d.current = dest.id;
  save();
}

export function moveShelf(id: string, delta: number): void {
  const list = library.data.shelves;
  const i = list.findIndex((s) => s.id === id);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= list.length) return;
  const [s] = list.splice(i, 1);
  list.splice(j, 0, s);
  save();
}

/* ---- 本・札の配置 ---- */

function findItem(shelf: Shelf, key: string): ShelfItem | undefined {
  return shelf.items.find((i) => keyOf(i) === key);
}
const shelfById = (id: string) => library.data.shelves.find((s) => s.id === id);

/** 本棚の中の指定の段・位置へ置く（重なった右側のものは押しのける）。段に入りきらなければ false */
export function placeItem(shelfId: string, key: string, row: number, x: number): boolean {
  const sh = shelfById(shelfId);
  const item = sh && findItem(sh, key);
  if (!sh || !item) return false;
  const from = item.row ?? 0;
  if (!placeAt(sh, item, row, x, library.data.books)) return false;
  if (from !== row) cascade(sh, from, library.data.books);
  save();
  return true;
}

/** 別の本棚へ移す（移した先の空いている所に並べる） */
export function moveToShelf(fromId: string, key: string, toId: string): void {
  const src = shelfById(fromId);
  const dst = shelfById(toId);
  const item = src && findItem(src, key);
  if (!src || !dst || !item || src === dst) return;
  src.items = src.items.filter((i) => i !== item);
  appendItem(dst, { ...$state.snapshot(item), row: undefined, x: undefined } as ShelfItem);
  save();
}

/** キーボードで左右に動かす（隣にくっついていれば入れ替える） */
export function nudgeItem(shelfId: string, key: string, dir: 1 | -1): boolean {
  const sh = shelfById(shelfId);
  const item = sh && findItem(sh, key);
  if (!sh || !item) return false;
  const moved = nudge(sh, item, dir, library.data.books);
  if (moved) save();
  return moved;
}

/** 幅が変わったもの（面陳・札の文字）の右側を詰め直す */
function reflow(item: ShelfItem) {
  for (const sh of library.data.shelves) if (sh.items.includes(item)) cascade(sh, item.row ?? 0, library.data.books, item);
}

/** 面陳の切り替え。幅が広がって段に入りきらなくなる場合は切り替えずに false */
export function setFaceOut(bookId: string, on: boolean): boolean {
  for (const s of library.data.shelves) {
    for (const i of s.items) {
      if (i.kind !== "book" || i.bookId !== bookId) continue;
      const row = i.row ?? 0;
      const wasOver = overflows(s, row, library.data.books);
      const saved = s.items.map((x) => [x, x.x] as const);
      i.faceOut = on;
      reflow(i);
      if (!wasOver && overflows(s, row, library.data.books)) {
        i.faceOut = !on;
        for (const [x, px] of saved) x.x = px;
        return false;
      }
    }
  }
  save();
  return true;
}

/** 色を設定する（undefined で自動配色に戻す） */
export function setBookColors(bookId: string, cover?: string, title?: string): void {
  const b = library.data.books[bookId];
  if (!b) return;
  b.coverColor = cover;
  b.titleColor = title;
  save();
}

/** 札を加える。pos を省くと空いている所に並べる */
export function addTag(shelfId: string, tag: Omit<TagItem, "kind" | "id" | "row" | "x">, pos?: { row: number; x: number }): string {
  const sh = shelfById(shelfId);
  const id = newId("tag");
  if (!sh) return id;
  const item: TagItem = { kind: "tag", id, ...tag };
  if (pos) {
    sh.items.push(item);
    const added = sh.items[sh.items.length - 1];
    if (!placeAt(sh, added, pos.row, pos.x, library.data.books)) {
      // その段に入りきらなければ、空いている所へ
      sh.items.pop();
      appendItem(sh, item);
    }
  } else appendItem(sh, item);
  save();
  return id;
}

export function updateTag(id: string, patch: Partial<Omit<TagItem, "kind" | "id">>): void {
  for (const s of library.data.shelves) {
    const t = s.items.find((i): i is TagItem => i.kind === "tag" && i.id === id);
    if (t) {
      Object.assign(t, patch);
      reflow(t);
    }
  }
  save();
}

export function removeTag(id: string): void {
  for (const s of library.data.shelves) {
    const i = s.items.findIndex((x) => x.kind === "tag" && x.id === id);
    if (i >= 0) s.items.splice(i, 1);
  }
  save();
}

function dropBook(bookId: string) {
  const d = library.data;
  for (const s of d.shelves) s.items = s.items.filter((i) => !(i.kind === "book" && i.bookId === bookId));
  delete d.books[bookId];
}

/** 本を削除する（本文・読書データごと。元に戻せない） */
export async function removeBook(bookId: string): Promise<void> {
  cancelWrite(`annotations/${bookId}`);
  forgetAnnotations(bookId);
  await deleteBook(bookId);
  dropBook(bookId);
  delete library.missing[bookId];
  save();
}

/* ---- 見た目 ---- */

export const SPINE_HEIGHT = 180;

/** 自動配色（表紙色・文字色）。どの組もコントラスト比 4.5:1 以上 */
export const AUTO_COLORS: [string, string][] = [
  ["#6b4423", "#f5ede3"],
  ["#2f4f6f", "#f3f9fd"],
  ["#55663a", "#fbf8ee"],
  ["#7a3b3b", "#fbeeee"],
  ["#3f5f5a", "#eef7f5"],
  ["#e8dcc6", "#3e2614"],
  ["#d7e6f2", "#0a3d6b"],
  ["#4a4a55", "#f0f0f2"],
  ["#8a5a2b", "#fff8ef"],
  ["#ecd9d3", "#5a2a2a"],
  ["#dfe6d2", "#33401f"],
  ["#1f3a52", "#e6f3fb"],
];

function hash(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
}

export function bookColors(b: BookEntry): { cover: string; title: string } {
  const [c, t] = AUTO_COLORS[hash(b.bookId) % AUTO_COLORS.length];
  return { cover: b.coverColor ?? c, title: b.titleColor ?? t };
}

/** 背景色の上で読みやすい文字色（濃い墨か白） */
export function readableOn(bg: string): string {
  return contrastRatio(bg, "#1a1a1c") >= contrastRatio(bg, "#ffffff") ? "#1a1a1c" : "#ffffff";
}

export const TAG_COLORS = [
  { value: "#fff3b0", label: "黄" },
  { value: "#ffd9e0", label: "桃" },
  { value: "#d7ecfb", label: "空" },
  { value: "#dff2d8", label: "若葉" },
  { value: "#ffffff", label: "白" },
  { value: "#6b4423", label: "焦茶" },
];
