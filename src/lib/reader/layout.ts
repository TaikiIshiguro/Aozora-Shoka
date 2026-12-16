import type { ReaderSettings } from "./settings";

/** 1ページ分の組版寸法と、画面上の配置 */
export interface Geometry {
  vertical: boolean;
  /** 見開きなら 2 */
  pagesPerView: 1 | 2;
  bookStyle: boolean;
  /** 紙面1枚の大きさ */
  pageW: number;
  pageH: number;
  /** 文字領域（行送り・字送りの整数倍） */
  textW: number;
  textH: number;
  /** ルビ・圏点のはみ出しを許すクリップ余白 */
  pad: number;
  /** 段（=ページ）間の距離。縦書きは下方向、横書きは右方向に段が並ぶ */
  step: number;
  charsPerLine: number;
  linesPerPage: number;
}

const BOOK_RATIO = 1.414; // 紙面の縦横比（A判）
const SPREAD_MIN_WIDTH = 880;

export function computeGeometry(viewW: number, viewH: number, s: ReaderSettings): Geometry {
  const vertical = s.writing === "vertical";
  const bookStyle = s.pageMode !== "full";
  const pagesPerView: 1 | 2 = s.pageMode === "spread" && viewW >= SPREAD_MIN_WIDTH ? 2 : 1;

  let pageW: number;
  let pageH: number;
  if (!bookStyle) {
    pageW = viewW;
    pageH = viewH;
  } else {
    // 余白を残して紙面を最大化（縦横比固定）
    const availW = (viewW - 48) / pagesPerView;
    const availH = viewH - 32;
    pageH = Math.min(availH, availW * BOOK_RATIO);
    pageW = pageH / BOOK_RATIO;
    if (pagesPerView === 1 && !vertical && s.charsPerLine === 0) {
      // 横書き単ページは読みやすい幅に
      pageW = Math.min(availW, Math.max(pageW, Math.min(availW, pageH * 0.8)));
    }
  }
  pageW = Math.floor(pageW);
  pageH = Math.floor(pageH);

  const fs = s.fontSize;
  const pitch = fs * s.lineHeight;
  const marginInline = bookStyle ? Math.max(fs * 2, (vertical ? pageH : pageW) * 0.08) : fs * 1.5;
  const marginBlock = bookStyle ? Math.max(fs * 2, (vertical ? pageW : pageH) * 0.08) : fs * 1.5;

  // inline = 文字が並ぶ方向、block = 行が進む方向
  const inlineAvail = (vertical ? pageH : pageW) - marginInline * 2;
  const blockAvail = (vertical ? pageW : pageH) - marginBlock * 2;

  const maxChars = Math.max(5, Math.floor(inlineAvail / fs));
  const chars = s.charsPerLine > 0 ? Math.min(s.charsPerLine, maxChars) : maxChars;
  const lines = Math.max(3, Math.floor(blockAvail / pitch));

  const inlineSize = chars * fs;
  const blockSize = Math.floor(lines * pitch);
  const textW = vertical ? blockSize : inlineSize;
  const textH = vertical ? inlineSize : blockSize;
  const pad = Math.ceil(fs * 0.75);

  return {
    vertical,
    pagesPerView,
    bookStyle,
    pageW,
    pageH,
    textW,
    textH,
    pad,
    step: (vertical ? textH : textW) + pad * 2,
    charsPerLine: chars,
    linesPerPage: lines,
  };
}
