/**
 * 書架データ（library.json）。仕様書 3.2 の構造。
 * フェーズ1では既定の本棚1つに本を追加するだけ（本棚の編集はフェーズ3）。
 */
import type { BookMeta } from "./api";
import { listBooks } from "./api";
import { readJson, writeJsonDebounced } from "./storage";

export interface BookEntry {
  bookId: string;
  title: string;
  author: string;
  charCount: number;
  coverColor?: string;
  titleColor?: string;
  addedAt: number;
}

export type ShelfItem =
  | { kind: "book"; bookId: string; faceOut: boolean }
  | { kind: "tag"; id: string; text: string; color: string; style: "pop" | "divider" };

export interface Shelf {
  id: string;
  name: string;
  items: ShelfItem[];
}

export interface Library {
  version: 1;
  shelves: Shelf[];
  books: Record<string, BookEntry>;
}

function emptyLibrary(): Library {
  return { version: 1, shelves: [{ id: "default", name: "本棚", items: [] }], books: {} };
}

export const library = $state<{ data: Library; loaded: boolean }>({ data: emptyLibrary(), loaded: false });

function save() {
  writeJsonDebounced("library", $state.snapshot(library.data));
}

export async function loadLibrary(): Promise<void> {
  const saved = await readJson<Library>("library");
  library.data = saved ?? emptyLibrary();
  // books/ にあるのに書架に無い本（library.json の消失時など）を補う
  const metas = await listBooks().catch(() => [] as BookMeta[]);
  let changed = !saved;
  for (const m of metas) {
    if (!library.data.books[m.id]) {
      addBookEntry(m, false);
      changed = true;
    }
  }
  library.loaded = true;
  if (changed) save();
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
    addedAt: prev?.addedAt ?? Date.now(),
  };
  const onShelf = d.shelves.some((s) => s.items.some((i) => i.kind === "book" && i.bookId === meta.id));
  if (!onShelf) d.shelves[0].items.push({ kind: "book", bookId: meta.id, faceOut: false });
  if (persist) save();
}

export function addBooks(metas: BookMeta[]): void {
  for (const m of metas) addBookEntry(m, false);
  save();
}

export function hasBook(id: string): boolean {
  return !!library.data.books[id];
}
