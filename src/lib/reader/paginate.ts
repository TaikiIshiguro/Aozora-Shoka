/**
 * ページ分割。
 *
 * 本文を章（大見出し / 改ページ注記）単位のチャンクに分け、各ページの開始位置を
 * 「チャンク内の文字オフセット」で求める。表示時は各ページに属する部分だけを
 * 切り出して描画するので、長い章でもページめくりは軽い。
 *
 * 開始位置の求め方: チャンクの一部（窓）を計測用の要素に CSS Multi-column で段組みし
 * （1段 = 1ページ）、各段の先頭文字を二分探索で特定する。最後の段の先頭から次の窓を始める。
 *
 * 文字オフセットはルビ（rt）を除く本文テキストの文字数。画像（外字・挿絵）と改行（空行）は1文字と数える。
 * しおり・ハイライトもこのオフセットで保存する（仕様書 3.3）。
 */
import type { Geometry } from "./layout";

export interface Seg {
  node: Node;
  start: number;
  len: number;
  img: boolean;
}

export interface Chunk {
  root: DocumentFragment;
  /** 文字オフセットの総数 */
  units: number;
  segs: Seg[];
}

/** 新しいページから始める見出し（中見出し・小見出しは続けて組む） */
const BREAK_BEFORE = new Set(["H1", "H2"]);

export function buildSegs(root: Node, base = 0): { segs: Seg[]; total: number } {
  const segs: Seg[] = [];
  let pos = base;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, {
    acceptNode: (n) =>
      n.nodeType === Node.ELEMENT_NODE && (n.nodeName === "RT" || n.nodeName === "RP") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
  });
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.nodeType === Node.TEXT_NODE) {
      const len = (n as Text).data.length;
      if (len) {
        segs.push({ node: n, start: pos, len, img: false });
        pos += len;
      }
    } else if (n.nodeName === "IMG" || n.nodeName === "BR") {
      segs.push({ node: n, start: pos, len: 1, img: true });
      pos += 1;
    }
  }
  return { segs, total: pos - base };
}

export function findSeg(segs: Seg[], pos: number): Seg | null {
  let lo = 0;
  let hi = segs.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const s = segs[mid];
    if (pos < s.start) hi = mid - 1;
    else if (pos >= s.start + s.len) lo = mid + 1;
    else return s;
  }
  return null;
}

function indexIn(n: Node): number {
  return Array.prototype.indexOf.call(n.parentNode!.childNodes, n);
}

/** 文字オフセット → DOM の境界点。ルビ・縦中横の途中では切らない */
function boundary(chunk: Chunk, pos: number): [Node, number] {
  if (pos >= chunk.units) return [chunk.root, chunk.root.childNodes.length];
  const seg = findSeg(chunk.segs, pos);
  if (!seg) return [chunk.root, chunk.root.childNodes.length];
  if (seg.img) return [seg.node.parentNode!, indexIn(seg.node)];
  const atomic = seg.node.parentElement?.closest("ruby, .tcy");
  if (atomic) return [atomic.parentNode!, indexIn(atomic)];
  return [seg.node, pos - seg.start];
}

/**
 * sliceHtml(chunk, s, …) が実際に切り出す先頭の位置。
 * ルビ・縦中横の途中で切らないため、s がそれらの中なら手前（要素の先頭）へずれる。
 */
export function sliceStart(chunk: Chunk, s: number): number {
  if (s <= 0 || s >= chunk.units) return Math.max(0, Math.min(s, chunk.units));
  const segs = chunk.segs;
  let lo = 0;
  let hi = segs.length - 1;
  let i = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (s < segs[mid].start) hi = mid - 1;
    else if (s >= segs[mid].start + segs[mid].len) lo = mid + 1;
    else {
      i = mid;
      break;
    }
  }
  if (i < 0 || segs[i].img) return s;
  const atomic = segs[i].node.parentElement?.closest("ruby, .tcy");
  if (!atomic) return s;
  while (i > 0 && atomic.contains(segs[i - 1].node)) i--;
  return segs[i].start;
}

/** チャンクの [from, to) の本文（ルビを除く）。空白はまとめ、max 字で切る */
export function chunkText(chunk: Chunk, from: number, to: number, max = Infinity): string {
  let out = "";
  const first = findSeg(chunk.segs, from);
  let i = first ? chunk.segs.indexOf(first) : 0;
  for (; i < chunk.segs.length && out.length < max * 2; i++) {
    const seg = chunk.segs[i];
    if (seg.start >= to) break;
    if (seg.img) {
      const n = seg.node as Element;
      out += n.nodeName === "BR" ? " " : (n.getAttribute("alt") ?? "");
      continue;
    }
    const a = Math.max(0, from - seg.start);
    const b = Math.min(seg.len, to - seg.start);
    out += (seg.node as Text).data.slice(a, b);
  }
  const t = out.replace(/\s+/g, " ").trim();
  return t.length > max ? t.slice(0, max) + "…" : t;
}

/** 1〜2桁の半角数字（前後に英数字が続かないもの）と、全角英数字の並び */
const ALNUM = /(?<![0-9A-Za-z.,])[0-9]{1,2}(?![0-9A-Za-z.,])|[０-９Ａ-Ｚａ-ｚ]+/g;

/**
 * 縦書き時の英数字の扱いを切り替えられるよう、該当箇所を span で囲んでおく。
 * 文字は変えないので文字オフセットには影響しない。表示は CSS（.alnum-*）で切り替える。
 */
function markAlnum(root: ParentNode): void {
  const doc = (root as Node).ownerDocument!;
  const walker = doc.createTreeWalker(root as Node, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) => ((n.parentElement?.closest("rt, rp, ruby, .tcy, h1") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT)),
  });
  const targets: Text[] = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    ALNUM.lastIndex = 0;
    if (ALNUM.test((n as Text).data)) targets.push(n as Text);
  }
  for (const t of targets) {
    const frag = doc.createDocumentFragment();
    let last = 0;
    for (const m of t.data.matchAll(ALNUM)) {
      if (m.index > last) frag.append(t.data.slice(last, m.index));
      const span = doc.createElement("span");
      span.className = /^[0-9]/.test(m[0]) ? "an-tcy" : "an-fw";
      span.textContent = m[0];
      frag.append(span);
      last = m.index + m[0].length;
    }
    if (last < t.data.length) frag.append(t.data.slice(last));
    t.replaceWith(frag);
  }
}

export interface TocEntry {
  level: number;
  text: string;
  /** 本全体での文字オフセット */
  offset: number;
}

/** 見出しから目次を作る */
export function buildToc(chunks: Chunk[], chunkBase: number[]): TocEntry[] {
  const toc: TocEntry[] = [];
  chunks.forEach((chunk, c) => {
    let si = 0;
    for (const h of Array.from(chunk.root.querySelectorAll("h2, h3, h4"))) {
      while (si < chunk.segs.length && !h.contains(chunk.segs[si].node)) si++;
      if (si >= chunk.segs.length) break;
      const clone = h.cloneNode(true) as Element;
      clone.querySelectorAll("rt, rp").forEach((e) => e.remove());
      const text = (clone.textContent ?? "").trim();
      if (text) toc.push({ level: Number(h.tagName[1]), text, offset: chunkBase[c] + chunk.segs[si].start });
    }
  });
  return toc;
}

export function splitChunks(contentHtml: string): Chunk[] {
  const tpl = document.createElement("template");
  tpl.innerHTML = contentHtml;
  markAlnum(tpl.content);
  const doc = tpl.content.ownerDocument;
  const chunks: Chunk[] = [];
  let buf: Element[] = [];
  const flush = () => {
    if (buf.length === 0) return;
    const root = doc.createDocumentFragment();
    root.append(...buf);
    const { segs, total } = buildSegs(root);
    chunks.push({ root, units: Math.max(1, total), segs });
    buf = [];
  };
  for (const el of Array.from(tpl.content.children)) {
    if (el.classList.contains("pagebreak")) {
      flush();
      continue;
    }
    if (BREAK_BEFORE.has(el.tagName)) flush();
    buf.push(el);
  }
  flush();
  if (chunks.length === 0) {
    const root = doc.createDocumentFragment();
    chunks.push({ root, units: 1, segs: [] });
  }
  return chunks;
}

/** チャンクの [s, e) を HTML として切り出す。段落の途中から始まる場合は .cont を付ける */
export function sliceHtml(chunk: Chunk, s: number, e: number): string {
  const doc = chunk.root.ownerDocument;
  const range = doc.createRange();
  const [sn, so] = boundary(chunk, s);
  const [en, eo] = boundary(chunk, e);
  range.setStart(sn, so);
  range.setEnd(en, eo);
  const frag = range.cloneContents();
  if (s > 0) {
    // 途中から始まるブロックの連鎖（div > p など）に印を付ける（字下げ・ぶら下げを最初の行に適用しない）
    let el = frag.firstElementChild;
    while (el && /^(P|H\d|DIV|SECTION)$/.test(el.tagName)) {
      // 原文側の対応ブロックの先頭から切り出し位置までに文字があれば「続き」
      const src = findSourceBlock(sn, el.tagName);
      if (!src) break; // ブロックの境目で切っている
      const pre = doc.createRange();
      pre.setStart(src, 0);
      pre.setEnd(sn, so);
      if (pre.toString().length > 0 || pre.cloneContents().querySelector("img")) el.classList.add("cont");
      el = el.firstElementChild;
    }
  }
  trimTrailingEmpty(frag);
  const div = document.createElement("div");
  div.append(frag);
  return div.innerHTML;
}

/** 終わりの位置が次の要素の先頭のとき、中身のない要素の殻が残るので取り除く */
function trimTrailingEmpty(node: ParentNode): void {
  for (let el = node.lastElementChild; el; el = node.lastElementChild) {
    if (el.tagName === "IMG" || el.tagName === "BR") return;
    if ((el.textContent ?? "") === "" && !el.querySelector("img, br")) {
      el.remove();
      continue;
    }
    trimTrailingEmpty(el);
    return;
  }
}

function findSourceBlock(n: Node, tag: string): Node | null {
  let cur: Node | null = n;
  while (cur) {
    if (cur.nodeType === Node.ELEMENT_NODE && (cur as Element).tagName === tag) return cur;
    cur = cur.parentNode;
  }
  return null;
}

/** チャンクごとのページ開始位置を、計測用の要素で求める */
export class Paginator {
  starts: number[][] = [];
  done: boolean[] = [];
  private flow: HTMLDivElement;
  private geo: Geometry | null = null;
  private cache = new Map<string, string>();
  private range = document.createRange();

  constructor(
    private chunks: Chunk[],
    host: HTMLElement,
  ) {
    const slot = document.createElement("div");
    slot.className = "page-slot measurer";
    slot.setAttribute("aria-hidden", "true");
    this.flow = document.createElement("div");
    this.flow.className = "flow measure";
    slot.append(this.flow);
    host.append(slot);
  }

  reset(geo: Geometry): void {
    this.geo = geo;
    this.starts = this.chunks.map(() => [0]);
    this.done = this.chunks.map(() => false);
    this.cache.clear();
  }

  /** 1ページ当たりの文字数の見込み（未計測チャンクのページ数推定用） */
  get perPage(): number {
    // 計測済みの範囲（途中まで計測したチャンクも含む）から求める。
    // 短いチャンク（扉・底本情報など）だけだと偏るので、十分な量がたまるまでは画面の大きさから見積もる
    let units = 0;
    let pages = 0;
    this.chunks.forEach((c, i) => {
      const st = this.starts[i];
      if (this.done[i]) {
        units += c.units;
        pages += st.length;
      } else if (st.length > 1) {
        units += st[st.length - 1];
        pages += st.length - 1;
      }
    });
    if (pages >= 20) return units / pages;
    const g = this.geo!;
    return Math.max(1, g.charsPerLine * g.linesPerPage * 0.85);
  }

  pageCount(c: number): number {
    if (this.done[c]) return this.starts[c].length;
    return Math.max(this.starts[c].length, Math.ceil(this.chunks[c].units / this.perPage));
  }

  /** 窓1つ分を計測する。チャンクの最後まで済んだら true */
  step(c: number): boolean {
    if (this.done[c]) return true;
    const geo = this.geo!;
    const chunk = this.chunks[c];
    const starts = this.starts[c];
    const s = starts[starts.length - 1];
    let win = Math.max(2000, Math.min(16000, Math.round(geo.charsPerLine * geo.linesPerPage * 4)));
    for (;;) {
      const e = Math.min(chunk.units, s + win);
      this.flow.innerHTML = sliceHtml(chunk, s, e);
      const { segs, total } = buildSegs(this.flow, s);
      const last = s + total; // 実際に入った範囲の終端（ルビ境界の補正で e と異なることがある）
      const f = this.flow.getBoundingClientRect();
      const colOf = (pos: number): number => this.columnOf(segs, pos, f, geo);
      const finished = e >= chunk.units;
      const lastCol = total > 0 ? colOf(last - 1) : 0;
      if (!finished && lastCol === 0) {
        win *= 2; // 1ページに収まってしまった → 窓を広げる
        if (s + win / 2 < chunk.units) continue;
      }
      for (let col = 1; col <= lastCol; col++) {
        // colOf(pos) >= col となる最小の pos
        let lo = starts[starts.length - 1] + 1;
        let hi = last - 1;
        while (lo < hi) {
          const mid = (lo + hi) >> 1;
          if (colOf(mid) >= col) hi = mid;
          else lo = mid + 1;
        }
        if (lo > starts[starts.length - 1]) starts.push(lo);
      }
      if (finished) this.done[c] = true;
      this.flow.innerHTML = "";
      return this.done[c];
    }
  }

  private columnOf(segs: Seg[], pos: number, f: DOMRect, geo: Geometry): number {
    const seg = findSeg(segs, pos);
    if (!seg) return 0;
    let r: DOMRect;
    if (seg.img) {
      r = (seg.node as Element).getBoundingClientRect();
    } else {
      const i = pos - seg.start;
      this.range.setStart(seg.node, i);
      this.range.setEnd(seg.node, i + 1);
      r = this.range.getBoundingClientRect();
    }
    const v = geo.vertical ? r.top + r.height / 2 - f.top : r.left + r.width / 2 - f.left;
    return Math.max(0, Math.floor(v / geo.step));
  }

  /** page が確定するまで計測する */
  ensurePage(c: number, page: number): void {
    while (!this.done[c] && this.starts[c].length <= page + 1) this.step(c);
  }

  /** チャンク内オフセットを含むページを確定させて返す */
  ensureOffset(c: number, off: number): number {
    while (!this.done[c] && this.starts[c][this.starts[c].length - 1] <= off) this.step(c);
    return this.pageOf(c, off);
  }

  pageOf(c: number, off: number): number {
    const st = this.starts[c];
    let lo = 0;
    let hi = st.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (st[mid] <= off) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  pageStart(c: number, page: number): number {
    return this.starts[c][Math.min(page, this.starts[c].length - 1)];
  }

  pageHtml(c: number, page: number): string {
    this.ensurePage(c, page);
    const st = this.starts[c];
    if (page >= st.length) return "";
    const key = `${c}:${page}`;
    let html = this.cache.get(key);
    if (html === undefined) {
      const e = page + 1 < st.length ? st[page + 1] : this.chunks[c].units;
      html = sliceHtml(this.chunks[c], st[page], e);
      if (this.cache.size > 48) this.cache.delete(this.cache.keys().next().value!);
      this.cache.set(key, html);
    }
    return html;
  }

  destroy(): void {
    this.flow.parentElement?.remove();
  }
}
