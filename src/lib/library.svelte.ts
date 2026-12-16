/**
 * 書架データ（library.json）。仕様書 3.2 の構造。
 * 本は必ずどれか1つの本棚に1回だけ並ぶ。並び順は items の配列順。
 */
import type { BookMeta } from "./api";
import { deleteBook, listBooks } from "./api";
import { forgetAnnotations } from "./annotations.svelte";
import { contrastRatio } from "./reader/contrast";
import { cancelWrite, readJson, writeJson, writeJsonDebounced } from "./storage";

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
}

export interface BookItem {
  kind: "book";
  bookId: string;
  faceOut: boolean;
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
  if (!shelfOf(meta.id)) currentShelf().items.push({ kind: "book", bookId: meta.id, faceOut: false });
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
  dest.items.push(...d.shelves[i].items.filter((x) => x.kind === "book"));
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

/* ---- 本・札の並べ替え ---- */

/**
 * from の index 番目を to の「並べ替え前の配列で index の位置」へ移す。
 * 同じ本棚の中なら移動元を抜いた分を詰める。戻り値は移動後の位置。
 */
export function moveItem(fromId: string, from: number, toId: string, to: number): number {
  const d = library.data;
  const src = d.shelves.find((s) => s.id === fromId);
  const dst = d.shelves.find((s) => s.id === toId);
  if (!src || !dst || from < 0 || from >= src.items.length) return from;
  let at = Math.max(0, Math.min(to, dst.items.length));
  if (src === dst && at > from) at -= 1;
  if (src === dst && at === from) return from;
  const [item] = src.items.splice(from, 1);
  dst.items.splice(at, 0, item);
  save();
  return at;
}

export function setFaceOut(bookId: string, on: boolean): void {
  for (const s of library.data.shelves) {
    for (const i of s.items) if (i.kind === "book" && i.bookId === bookId) i.faceOut = on;
  }
  save();
}

/** 色を設定する（undefined で自動配色に戻す） */
export function setBookColors(bookId: string, cover?: string, title?: string): void {
  const b = library.data.books[bookId];
  if (!b) return;
  b.coverColor = cover;
  b.titleColor = title;
  save();
}

export function addTag(shelfId: string, at: number, tag: Omit<TagItem, "kind" | "id">): string {
  const s = library.data.shelves.find((s) => s.id === shelfId);
  const id = newId("tag");
  if (!s) return id;
  s.items.splice(Math.max(0, Math.min(at, s.items.length)), 0, { kind: "tag", id, ...tag });
  save();
  return id;
}

export function updateTag(id: string, patch: Partial<Omit<TagItem, "kind" | "id">>): void {
  for (const s of library.data.shelves) {
    const t = s.items.find((i): i is TagItem => i.kind === "tag" && i.id === id);
    if (t) Object.assign(t, patch);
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

/**
 * 背表紙の幅: 文字数の対数で 24〜64px（5,000字→24px、50,000字→44px、500,000字→64px）。
 * 最小 24px は押せる部分の大きさの基準（WCAG 2.2 達成基準 2.5.8）に合わせたもの。
 */
export function spineWidth(chars: number): number {
  const t = (Math.log10(Math.max(chars, 1)) - Math.log10(5000)) / 2;
  return Math.round(24 + 40 * Math.min(1, Math.max(0, t)));
}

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
