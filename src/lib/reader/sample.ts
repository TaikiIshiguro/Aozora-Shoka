/**
 * 組版試作用のサンプル本文（試作のために書いたオリジナルの文章）。
 * 正規化済み本文 HTML の形式（フェーズ1でパーサが出力する形式）に合わせている。
 *  - 見出し: <h2>、改ページ: <div class="pagebreak">
 *  - ルビ: <ruby>、傍点: <em class="sesame">、縦中横: <span class="tcy">
 */

const PARAGRAPHS = [
  "　その<ruby>町<rt>まち</rt></ruby>の外れには、古い<ruby>書肆<rt>しょし</rt></ruby>が一軒あった。<ruby>硝子戸<rt>ガラスど</rt></ruby>の向こうには天井まで届く本棚が並び、背表紙の色はどれも日に焼けて、淡い<ruby>飴色<rt>あめいろ</rt></ruby>に揃っていた。",
  "　店の主人は毎朝<span class=\"tcy\">7</span>時に戸を開け、棚の埃を<ruby>刷毛<rt>はけ</rt></ruby>で払った。それから窓を少しだけ開けて、<em class=\"sesame\">空の色</em>を確かめるのが<ruby>習<rt>なら</rt></ruby>いであった。晴れた日には、店の奥まで青い光が差しこんだ。",
  "「本というものは、読まれるのを待っているのです」と主人はよく言った。「待つことには慣れていますが、<ruby>退屈<rt>たいくつ</rt></ruby>はしているでしょう」",
  "　少年は学校の帰りに、きまってその店へ寄った。買う金はなかったが、主人は何も言わなかった。少年は棚の前に座りこみ、<span class=\"tcy\">20</span>頁ほど読んでは本を元の場所へ戻した。翌日にはその続きを読んだ。",
  "　ある雨の日、少年は棚のいちばん上の段に、背表紙に何も書かれていない一冊を見つけた。<ruby>脚立<rt>きゃたつ</rt></ruby>に上って手を伸ばすと、本は思いのほか軽く、ひらくと中は真っ白であった。いや、よく見ると、紙の奥に薄く雲のようなものが流れていた。",
  "　主人はそれを見て、少しだけ笑った。「それはまだ誰にも読まれていない本です。読む人が来るまで、ずっと空を映しているのですよ」。少年は意味が分からず、ただ頁をめくった。めくるたびに、雲はゆっくりと形を変えた。",
  "　Aozora Bunko のように、English words や 2026 年といった英数字が混じる行も、縦書きでの扱いを確かめるために置いておく。ABC、123、Tokyo。",
  "　季節がいくつか巡り、少年は背が伸びて、棚のいちばん上にも脚立なしで手が届くようになった。それでも店へ通うことはやめなかった。読み終えた本の数を数えたことはなかったが、店の棚の端から端までを、たぶん二度は往復していた。",
];

const CHAPTER_NAMES = [
  "一　書肆",
  "二　雨の日",
  "三　白い本",
  "四　空の頁",
  "五　季節",
  "六　長い冬（長編チャンクの試験）",
  "七　春",
  "八　棚の端",
];

function chapter(title: string, repeat: number): string {
  const body: string[] = [`<h2>${title}</h2>`];
  for (let r = 0; r < repeat; r++) {
    for (const p of PARAGRAPHS) body.push(`<p>${p}</p>`);
  }
  return body.join("");
}

export function sampleBookHtml(): string {
  const parts: string[] = [
    '<h1 class="book-title">空を映す本<br><span class="book-author">（試作用サンプル）</span></h1>',
    '<div class="pagebreak"></div>',
  ];
  CHAPTER_NAMES.forEach((name, i) => {
    // 6章だけ極端に長くして、長いチャンクの描画性能を確かめる
    parts.push(chapter(name, i === 5 ? 60 : 4 + (i % 3) * 2));
  });
  parts.push('<div class="pagebreak"></div><p class="colophon">（終）</p>');
  return parts.join("");
}
