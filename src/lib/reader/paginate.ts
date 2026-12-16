/**
 * 本文を章（大・中見出し / 改ページ）単位のチャンクに分け、
 * チャンクごとに CSS Multi-column で段組みして 1段 = 1ページとする。
 * 段の並ぶ向きは横書きなら右、縦書きなら下になるが、
 * 表示側（PageSlot）が該当ページの位置だけを切り抜くので向きは問題にならない。
 */
import type { Geometry } from "./layout";

export interface Chunk {
  html: string;
  /** ルビを除いた文字数 */
  chars: number;
}

const BREAK_BEFORE = new Set(["H1", "H2", "H3"]);

export function splitChunks(contentHtml: string): Chunk[] {
  const tpl = document.createElement("template");
  tpl.innerHTML = contentHtml;
  const chunks: Chunk[] = [];
  let buf: Element[] = [];
  const flush = () => {
    if (buf.length === 0) return;
    const holder = document.createElement("div");
    holder.append(...buf.map((e) => e.cloneNode(true)));
    holder.querySelectorAll("rt, rp").forEach((e) => e.remove());
    const chars = (holder.textContent ?? "").replace(/\s/g, "").length;
    // 末尾の要素の中に計測用の印を置く（ブロック要素だと余計な空ページが生じうる）
    const last = buf[buf.length - 1].cloneNode(true) as Element;
    last.insertAdjacentHTML("beforeend", '<span class="chunk-end"></span>');
    const html = buf.slice(0, -1).map((e) => e.outerHTML).join("") + last.outerHTML;
    chunks.push({ html, chars });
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
  return chunks;
}

/** 非表示の計測用要素でチャンクのページ数を数える */
export class Measurer {
  private flow: HTMLDivElement;

  constructor(host: HTMLElement) {
    const slot = document.createElement("div");
    slot.className = "page-slot measurer";
    slot.setAttribute("aria-hidden", "true");
    this.flow = document.createElement("div");
    this.flow.className = "flow";
    slot.append(this.flow);
    host.append(slot);
  }

  pages(chunk: Chunk, geo: Geometry): number {
    this.flow.innerHTML = chunk.html;
    const end = this.flow.querySelector(".chunk-end");
    if (!end) return 1;
    const f = this.flow.getBoundingClientRect();
    const e = end.getBoundingClientRect();
    const pos = geo.vertical ? e.top - f.top : e.left - f.left;
    return Math.max(1, Math.floor(pos / geo.step) + 1);
  }

  destroy(): void {
    this.flow.parentElement?.remove();
  }
}
