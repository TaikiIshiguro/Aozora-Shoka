/**
 * 本棚の配置（3段・自由配置）。
 * 本と札はそれぞれ段（row: 0〜2）と、段の左端からの位置（x: px）を持つ。
 * 重なったときは右側のものを押して隙間を空ける（本棚の本を横へずらすのと同じ）。
 * 段の長さに上限は無く、画面より長くなった本棚は横にスクロールする。
 */
import type { BookEntry, Shelf, ShelfItem } from "../library.svelte";

export const ROWS = 3;
/** 1段の高さ（上の隙間 + 本の高さ + 棚板） */
export const ROW_H = 212;
export const TOP_GAP = 14;
export const ITEM_H = 180;
/** 棚の内側の左右の余白 */
export const PAD = 16;
/** 隣り合うもの同士の間隔 */
export const GAP = 2;
/** 新しく並べるとき、この幅に収まる段から使う */
export const BASE_WIDTH = 960;
/** キーボードで動かす1回の量 */
export const STEP = 24;

type Books = Record<string, BookEntry>;

const SPINE_MIN = 24;

/** 背表紙の幅: 文字数の対数で 24〜64px（5,000字→24px、50,000字→44px、500,000字→64px） */
export function spineWidth(chars: number): number {
  const t = (Math.log10(Math.max(chars, 1)) - Math.log10(5000)) / 2;
  return Math.round(SPINE_MIN + 40 * Math.min(1, Math.max(0, t)));
}

/** ポップ型の札の幅（文字数から決める。表示と配置で同じ値を使う） */
export function popWidth(text: string): number {
  return Math.max(72, Math.min(150, Math.round(26 + [...text].length * 15)));
}

export function itemWidth(item: ShelfItem, books: Books): number {
  if (item.kind === "tag") return item.style === "divider" ? 32 : popWidth(item.text);
  if (item.faceOut) return 128;
  return spineWidth(books[item.bookId]?.charCount ?? 0);
}

export const keyOf = (i: ShelfItem) => (i.kind === "book" ? `b:${i.bookId}` : `t:${i.id}`);
const rowOf = (i: ShelfItem) => Math.max(0, Math.min(ROWS - 1, i.row ?? 0));

interface Slot {
  item: ShelfItem;
  x: number;
  w: number;
}

function rowSlots(shelf: Shelf, row: number, books: Books, exclude?: ShelfItem): Slot[] {
  return shelf.items
    .filter((i) => i !== exclude && i.x !== undefined && rowOf(i) === row)
    .map((i) => ({ item: i, x: i.x!, w: itemWidth(i, books) }))
    .sort((a, b) => a.x - b.x);
}

/** 段の右端（何も無ければ 0） */
function rowEnd(shelf: Shelf, row: number, books: Books): number {
  return rowSlots(shelf, row, books).reduce((m, s) => Math.max(m, s.x + s.w), 0);
}

/** 本棚の中身の右端（横スクロールの幅に使う） */
export function extent(shelf: Shelf, books: Books): number {
  let m = 0;
  for (let r = 0; r < ROWS; r++) m = Math.max(m, rowEnd(shelf, r, books));
  return m;
}

/** 読む順（上の段から、左から）に並べ直す。キーボード操作と書き出しの順序になる */
export function sortItems(shelf: Shelf): void {
  shelf.items.sort((a, b) => rowOf(a) - rowOf(b) || (a.x ?? 0) - (b.x ?? 0));
}

/** 重なりを解消する: 左から順に、前のものに重なっていれば右へ押す。first は同じ位置のとき優先する */
export function cascade(shelf: Shelf, row: number, books: Books, first?: ShelfItem): void {
  const slots = rowSlots(shelf, row, books).sort((a, b) => a.x - b.x || (a.item === first ? -1 : b.item === first ? 1 : 0));
  for (let i = 1; i < slots.length; i++) {
    const min = slots[i - 1].x + slots[i - 1].w + GAP;
    if (slots[i].x < min) {
      slots[i].x = min;
      slots[i].item.x = min;
    }
  }
}

/** 新しく並べる位置: BASE_WIDTH に収まる最初の段の右端。どこにも収まらなければいちばん短い段の右端 */
export function appendPos(shelf: Shelf, item: ShelfItem, books: Books): { row: number; x: number } {
  const w = itemWidth(item, books);
  let best = { row: 0, x: Infinity };
  for (let r = 0; r < ROWS; r++) {
    const end = rowEnd(shelf, r, books);
    const x = end ? end + GAP : 0;
    if (x + w <= BASE_WIDTH) return { row: r, x };
    if (x < best.x) best = { row: r, x };
  }
  return best;
}

/**
 * row の x に置こうとしたときの実際の位置。
 * 重なる相手のうち、中心が置くものより左にあるものはその右隣へずらす（右にあるものは押しのける）。
 */
export function resolveX(shelf: Shelf, item: ShelfItem, row: number, x: number, books: Books): number {
  const w = itemWidth(item, books);
  x = Math.max(0, Math.round(x));
  for (const o of rowSlots(shelf, row, books, item)) {
    if (o.x < x + w && o.x + o.w > x && o.x + o.w / 2 <= x + w / 2) x = o.x + o.w + GAP;
  }
  return x;
}

/** row の x に置き、重なった右側のものを押しのける */
export function placeAt(shelf: Shelf, item: ShelfItem, row: number, x: number, books: Books): void {
  row = Math.max(0, Math.min(ROWS - 1, row));
  item.x = resolveX(shelf, item, row, x, books);
  item.row = row;
  cascade(shelf, row, books, item);
  sortItems(shelf);
}

/** 位置を持たないもの（以前の形式のデータや、他の端末から読み込んだもの）を並べる。変更があれば true */
export function layoutMissing(shelf: Shelf, books: Books): boolean {
  let changed = false;
  for (const item of shelf.items) {
    if (item.x !== undefined && item.row !== undefined && item.row >= 0 && item.row < ROWS) continue;
    item.x = undefined;
    const p = appendPos(shelf, item, books);
    item.row = p.row;
    item.x = p.x;
    changed = true;
  }
  for (let r = 0; r < ROWS; r++) cascade(shelf, r, books);
  sortItems(shelf);
  return changed;
}

/**
 * キーボードで左右に動かす。隙間があれば STEP ずつ詰め、隣にくっついていれば隣と入れ替える。
 * 動かせなければ false
 */
export function nudge(shelf: Shelf, item: ShelfItem, dir: 1 | -1, books: Books): boolean {
  const row = rowOf(item);
  const slots = rowSlots(shelf, row, books);
  const i = slots.findIndex((s) => s.item === item);
  if (i < 0) return false;
  const me = slots[i];
  if (dir < 0) {
    const left = slots[i - 1];
    const space = left ? me.x - (left.x + left.w + GAP) : me.x;
    if (space > 0) item.x = me.x - Math.min(STEP, space);
    else if (left) {
      item.x = left.x;
      left.item.x = left.x + me.w + GAP;
    } else return false;
  } else {
    const right = slots[i + 1];
    const space = right ? right.x - (me.x + me.w + GAP) : Infinity;
    if (space > 0) item.x = me.x + Math.min(STEP, space);
    else {
      right.item.x = me.x;
      item.x = me.x + right.w + GAP;
    }
  }
  cascade(shelf, row, books, item);
  sortItems(shelf);
  return true;
}

/** 段の中で左から何番目か（1から） */
export function orderInRow(shelf: Shelf, item: ShelfItem, books: Books): number {
  return rowSlots(shelf, rowOf(item), books).findIndex((s) => s.item === item) + 1;
}
