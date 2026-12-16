/**
 * 本ごとの読書データ（annotations/{bookId}.json）。仕様書 3.2。
 * 同じ本を複数のタブで開いても同じオブジェクトを共有し、上書きし合わないようにする。
 */
import type { ReaderSettings } from "./reader/settings";
import { readJson, writeJsonDebounced } from "./storage";

export interface Anchor {
  offset: number;
}

export interface Bookmark {
  id: string;
  name: string;
  at: Anchor;
  createdAt: number;
  /** 名前を変えた日時（インポートの統合で新しい方を採るため） */
  updatedAt?: number;
}

export type HighlightColor = "yellow" | "sky" | "pink" | "green" | "orange";

export interface Highlight {
  id: string;
  range: [Anchor, Anchor];
  color: HighlightColor;
  note?: string;
  /** 抜粋（一覧表示用。ルビを除く） */
  text?: string;
  createdAt: number;
  /** 色・メモを変えた日時 */
  updatedAt?: number;
}

export interface Annotations {
  lastPosition?: Anchor;
  /** 最後に読んだ（位置を保存した）日時 */
  lastReadAt?: number;
  /** この本だけの表示設定（既定値との差分） */
  settings?: Partial<ReaderSettings>;
  bookmarks: Bookmark[];
  highlights: Highlight[];
}

const cache = new Map<string, Promise<Annotations>>();

export function loadAnnotations(bookId: string): Promise<Annotations> {
  let p = cache.get(bookId);
  if (!p) {
    p = readJson<Partial<Annotations> & { lastPosition?: { offset?: number; chunk?: number; frac?: number } }>(`annotations/${bookId}`).then(
      (raw) => {
        const a = $state<Annotations>({ bookmarks: [], highlights: [], ...(raw ?? {}) } as Annotations);
        return a;
      },
    );
    cache.set(bookId, p);
  }
  return p;
}

export function saveAnnotations(bookId: string, a: Annotations): void {
  writeJsonDebounced(`annotations/${bookId}`, $state.snapshot(a));
}

export const newAnnotationId = (p: string) => `${p}-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

/** インポート時にすべてのキャッシュを捨てる（開いている本のタブは先に閉じておくこと） */
export function forgetAllAnnotations(): void {
  cache.clear();
}

/** 本の削除時にキャッシュを捨てる */
export function forgetAnnotations(bookId: string): void {
  cache.delete(bookId);
}
