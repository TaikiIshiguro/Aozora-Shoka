/**
 * インポートの反映（仕様書 4.7）。
 * - 置き換え: 書架・設定・読書データを、書き出したときの状態にする。
 *   手元にあってファイルに無い本は消さず、本棚に並べ直す（読書データは空になる）。
 * - 統合: 本棚・本・札・しおり・ハイライトを ID で突き合わせて足し合わせる。
 *   同じものが両方にあれば、更新日時の新しい方を採る（読書位置は最後に読んだ方）。
 * 開いている本のタブは、反映の前に閉じておくこと（読書データを共有しているため）。
 */
import { installBackupBooks, type BackupContents } from "./api";
import { forgetAllAnnotations, type Annotations } from "./annotations.svelte";
import { library, loadLibrary, replaceLibrary, type Library, type Shelf, type ShelfItem } from "./library.svelte";
import { replacePrefs } from "./prefs.svelte";
import { flushWrites, readJson, writeJson } from "./storage";

export type ImportMode = "merge" | "replace";

export interface BackupSummary {
  exportedAt: number;
  shelves: number;
  books: number;
  /** ファイルにも手元にも本文が無い本（読み込み後に「未取得」になる） */
  withoutText: number;
  /** zip に入っている本文のうち、手元に無いもの */
  textIncluded: number;
  bookmarks: number;
  highlights: number;
}

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);

/** 書架データの形を確かめ、壊れた項目は捨てる */
function normalizeLibrary(raw: unknown): Library {
  if (!isObj(raw) || !Array.isArray(raw.shelves) || !isObj(raw.books)) throw new Error("書架のデータが壊れています");
  const books: Library["books"] = {};
  for (const [id, b] of Object.entries(raw.books)) {
    if (isObj(b) && typeof b.title === "string") books[id] = { ...(b as object), bookId: id } as Library["books"][string];
  }
  const shelves: Shelf[] = [];
  for (const s of raw.shelves) {
    if (!isObj(s) || typeof s.id !== "string" || !Array.isArray(s.items)) continue;
    const items = (s.items as unknown[]).filter((i): i is ShelfItem => {
      if (!isObj(i)) return false;
      if (i.kind === "book") return typeof i.bookId === "string" && !!books[i.bookId];
      return i.kind === "tag" && typeof i.id === "string" && typeof i.text === "string";
    });
    shelves.push({ id: s.id, name: typeof s.name === "string" ? s.name : "本棚", items });
  }
  if (!shelves.length) shelves.push({ id: "default", name: "本棚", items: [] });
  const current = typeof raw.current === "string" && shelves.some((s) => s.id === raw.current) ? raw.current : shelves[0].id;
  return { version: 1, shelves, books, current };
}

function normalizeAnn(raw: unknown): Annotations | null {
  if (!isObj(raw)) return null;
  return {
    ...(raw as object),
    bookmarks: Array.isArray(raw.bookmarks) ? raw.bookmarks.filter((b) => isObj(b) && typeof b.id === "string") : [],
    highlights: Array.isArray(raw.highlights) ? raw.highlights.filter((h) => isObj(h) && typeof h.id === "string") : [],
  } as Annotations;
}

export function summarize(contents: BackupContents): BackupSummary {
  const c = $state.snapshot(contents) as BackupContents;
  const lib = normalizeLibrary(c.backup.library);
  const included = new Set(c.booksIncluded);
  const ids = Object.keys(lib.books);
  const local = (id: string) => !!library.data.books[id] && !library.missing[id];
  let bookmarks = 0;
  let highlights = 0;
  for (const a of Object.values(c.backup.annotations ?? {})) {
    const n = normalizeAnn(a);
    bookmarks += n?.bookmarks.length ?? 0;
    highlights += n?.highlights.length ?? 0;
  }
  return {
    exportedAt: c.backup.exportedAt,
    shelves: lib.shelves.length,
    books: ids.length,
    withoutText: ids.filter((id) => !local(id) && !included.has(id)).length,
    textIncluded: ids.filter((id) => !local(id) && included.has(id)).length,
    bookmarks,
    highlights,
  };
}

/* ---- 統合 ---- */

export function mergeLibrary(local: Library, inc: Library): Library {
  const out: Library = structuredClone(local);
  for (const [id, b] of Object.entries(inc.books)) {
    const cur = out.books[id];
    out.books[id] = cur ? { ...b, ...cur, coverColor: cur.coverColor ?? b.coverColor, titleColor: cur.titleColor ?? b.titleColor } : b;
  }
  const placed = new Set<string>();
  const tags = new Set<string>();
  for (const s of out.shelves) for (const i of s.items) i.kind === "book" ? placed.add(i.bookId) : tags.add(i.id);
  for (const s of inc.shelves) {
    let target = out.shelves.find((x) => x.id === s.id);
    // 手元にある本棚へ足すものは、手元の本と重ならないよう位置を付け直す（読み込み後に空いている所へ並ぶ）
    const relocate = !!target;
    if (!target) {
      target = { id: s.id, name: s.name, items: [] };
      out.shelves.push(target);
    }
    for (const it of s.items) {
      if (it.kind === "book") {
        if (placed.has(it.bookId)) continue;
        placed.add(it.bookId);
      } else {
        if (tags.has(it.id)) continue;
        tags.add(it.id);
      }
      const copy = structuredClone(it);
      if (relocate) {
        delete copy.row;
        delete copy.x;
      }
      target.items.push(copy);
    }
  }
  return out;
}

const stamp = (x: { updatedAt?: number; createdAt?: number }) => x.updatedAt ?? x.createdAt ?? 0;

function mergeById<T extends { id: string; updatedAt?: number; createdAt?: number }>(a: T[], b: T[]): T[] {
  const map = new Map(a.map((x) => [x.id, x]));
  for (const x of b) {
    const cur = map.get(x.id);
    if (!cur || stamp(x) > stamp(cur)) map.set(x.id, x);
  }
  return [...map.values()];
}

export function mergeAnnotations(local: Annotations | null, inc: Annotations): Annotations {
  if (!local) return inc;
  const out: Annotations = { ...local };
  if ((inc.lastReadAt ?? 0) > (local.lastReadAt ?? 0)) {
    out.lastPosition = inc.lastPosition ?? local.lastPosition;
    out.lastReadAt = inc.lastReadAt;
    if (inc.settings) out.settings = inc.settings;
  }
  out.bookmarks = mergeById(local.bookmarks ?? [], inc.bookmarks);
  out.highlights = mergeById(local.highlights ?? [], inc.highlights);
  return out;
}

/** 読み込んだ内容を反映する。展開した本文の冊数を返す */
export async function applyBackup(path: string, contents: BackupContents, mode: ImportMode): Promise<{ installed: number }> {
  // 画面の $state に入っていた場合に備え、ただのオブジェクトにしてから扱う（structuredClone できるように）
  const c = $state.snapshot(contents) as BackupContents;
  const inc = normalizeLibrary(c.backup.library);
  await flushWrites();
  const before = Object.keys(library.data.books);
  const incAnn = Object.entries(c.backup.annotations ?? {}).flatMap(([id, a]) => {
    const n = normalizeAnn(a);
    return n && /^[A-Za-z0-9-]+$/.test(id) ? [[id, n] as const] : [];
  });

  // 書き込む内容をすべて先に組み立てる（途中で失敗して中途半端に反映されないように）
  const lib = mode === "replace" ? inc : mergeLibrary($state.snapshot(library.data) as Library, inc);
  const annWrites: (readonly [string, Annotations])[] = [];
  if (mode === "replace") {
    const ids = new Set(incAnn.map(([id]) => id));
    annWrites.push(...incAnn);
    for (const id of before) if (!ids.has(id)) annWrites.push([id, { bookmarks: [], highlights: [] }]);
  } else {
    for (const [id, a] of incAnn) annWrites.push([id, mergeAnnotations(normalizeAnn(await readJson(`annotations/${id}`)), a)]);
  }

  const installed = c.booksIncluded.length ? await installBackupBooks(path) : [];
  forgetAllAnnotations();
  for (const [id, a] of annWrites) await writeJson(`annotations/${id}`, a);
  await replaceLibrary(lib);
  if (mode === "replace") await replacePrefs(c.backup.settings);
  // 手元の本文と突き合わせる（手元にしか無い本は本棚に並べ直し、本文の無い本は「未取得」にする）
  await loadLibrary();
  return { installed: installed.length };
}
