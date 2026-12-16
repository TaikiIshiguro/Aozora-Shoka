/**
 * ハイライト・メモ・しおりのための、表示中のページ（DOM）と文字オフセットの相互変換と、
 * ハイライトの描画（CSS Custom Highlight API）。
 *
 * 各ページの .flow には data-base（そのページ先頭の、本全体での文字オフセット）を持たせる。
 * ページ内の文字の数え方は paginate.ts と同じ（ルビを除く本文、画像・改行は1文字）。
 * ハイライトは DOM を書き換えずに描くので、ページ分割に影響しない。
 */
import type { HighlightColor } from "../annotations.svelte";
import { buildSegs, findSeg, type Seg } from "./paginate";

export const HIGHLIGHT_COLORS: { value: HighlightColor; label: string; swatch: string; pattern: string }[] = [
  { value: "yellow", label: "黄", swatch: "#ffd84d", pattern: "実線" },
  { value: "sky", label: "水色", swatch: "#7cc4f5", pattern: "二重線" },
  { value: "pink", label: "桃", swatch: "#f7a1bf", pattern: "波線" },
  { value: "green", label: "緑", swatch: "#8fd694", pattern: "点線" },
  { value: "orange", label: "橙", swatch: "#ffb366", pattern: "破線" },
];

export const colorLabel = (c: HighlightColor) => HIGHLIGHT_COLORS.find((x) => x.value === c)?.label ?? c;

export interface PageFlow {
  el: HTMLElement;
  base: number;
  segs: Seg[];
  total: number;
}

export function pageFlow(el: HTMLElement): PageFlow {
  const base = Number(el.dataset.base ?? 0);
  const { segs, total } = buildSegs(el, base);
  return { el, base, segs, total };
}

/** DOM の境界点 → 本全体の文字オフセット（null = 本文の外） */
export function pointOffset(node: Node, offset: number): number | null {
  const start = node.nodeType === Node.ELEMENT_NODE ? (node as Element) : node.parentElement;
  const flow = start?.closest<HTMLElement>(".flow[data-base]");
  if (!flow) return null;
  const r = document.createRange();
  r.setStart(flow, 0);
  r.setEnd(node, offset);
  return Number(flow.dataset.base) + buildSegs(r.cloneContents()).total;
}

/** 選択範囲 → [開始, 終了) の文字オフセット */
export function rangeOffsets(range: Range): [number, number] | null {
  const s = pointOffset(range.startContainer, range.startOffset);
  const e = pointOffset(range.endContainer, range.endOffset);
  if (s === null || e === null) return null;
  return s < e ? [s, e] : e < s ? [e, s] : null;
}

/** ページ内の [from, to)（本全体のオフセット）を DOM の Range にする。ページ外なら null */
export function domRange(pf: PageFlow, from: number, to: number): Range | null {
  const s = Math.max(from, pf.base);
  const e = Math.min(to, pf.base + pf.total);
  if (s >= e) return null;
  const a = findSeg(pf.segs, s);
  const b = findSeg(pf.segs, e - 1);
  if (!a || !b) return null;
  const r = document.createRange();
  if (a.img) r.setStartBefore(a.node);
  else r.setStart(a.node, s - a.start);
  if (b.img) r.setEndAfter(b.node);
  else r.setEnd(b.node, e - b.start);
  return r;
}

/* ---- 描画（全タブ共通の Highlight を色ごとに1つ持ち、タブごとの範囲をまとめる） ---- */

const owners = new Map<string, Map<HighlightColor, Range[]>>();

function rebuild(color: HighlightColor) {
  if (!("highlights" in CSS)) return;
  const all: Range[] = [];
  for (const m of owners.values()) all.push(...(m.get(color) ?? []));
  const name = `hl-${color}`;
  if (all.length) CSS.highlights.set(name, new Highlight(...all));
  else CSS.highlights.delete(name);
}

export function setOwnerRanges(owner: string, ranges: Map<HighlightColor, Range[]>): void {
  owners.set(owner, ranges);
  for (const c of HIGHLIGHT_COLORS) rebuild(c.value);
}

export function clearOwner(owner: string): void {
  owners.delete(owner);
  for (const c of HIGHLIGHT_COLORS) rebuild(c.value);
}

/**
 * 縦書きのハイライトの線を引く位置: 範囲の各行（列）の右端に沿った縦の線分。
 * WebView2 はハイライトの下線の位置（text-underline-position）を反映しないため、線は自前で描く。
 * ルビ（rt）の文字は除き、同じ列で続いている部分は1本にまとめる。
 */
export function columnLines(range: Range): { right: number; top: number; bottom: number }[] {
  const root = range.commonAncestorContainer;
  const rects: DOMRect[] = [];
  const add = (node: Text) => {
    const r = document.createRange();
    r.selectNodeContents(node);
    if (node === range.startContainer) r.setStart(node, range.startOffset);
    if (node === range.endContainer) r.setEnd(node, range.endOffset);
    for (const rect of r.getClientRects()) if (rect.height > 0 && rect.width > 0) rects.push(rect);
  };
  if (root.nodeType === Node.TEXT_NODE) add(root as Text);
  else {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) =>
        n.parentElement?.closest("rt, rp") ? NodeFilter.FILTER_REJECT : range.intersectsNode(n) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT,
    });
    for (let n = walker.nextNode(); n; n = walker.nextNode()) add(n as Text);
  }
  rects.sort((a, b) => b.right - a.right || a.top - b.top);
  const lines: { right: number; top: number; bottom: number }[] = [];
  for (const r of rects) {
    const last = lines[lines.length - 1];
    if (last && Math.abs(last.right - r.right) < 3 && r.top <= last.bottom + 4) last.bottom = Math.max(last.bottom, r.bottom);
    else lines.push({ right: r.right, top: r.top, bottom: r.bottom });
  }
  return lines;
}
