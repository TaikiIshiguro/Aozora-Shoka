//! 青空文庫の本文（注記付きテキスト / XHTML）を、表示用の正規化 HTML に変換する。
//!
//! 正規化 HTML の要素（フロントの reader.css が対応）:
//! - ブロック: `p`（1行=1段落、空行は `<p><br></p>`）、`h2`/`h3`/`h4`（大・中・小見出し）、
//!   `div.ind`（字下げブロック）、`div.pagebreak`（改ページ）、`div.kei`（罫囲み）、
//!   `h1.book-title`（扉）、`section.biblio`（底本情報）
//! - インライン: `ruby`/`rt`、`em.e-*`（傍点）、`span.ul-*`（傍線）、`b`、`i`、`sup`、`sub`、
//!   `span.big1`〜`span.big6` / `span.small1`〜（文字の大きさ）、`span.tcy`（縦中横）、
//!   `span.warichu`（割り注）、`sub.kaeriten` / `sup.okurigana`（返り点）、
//!   `img.gaiji` / `span.gaiji-x`（変換できない外字）、`img.illust`（挿絵）

pub mod gaiji;
pub mod text;
pub mod xhtml;

use serde::Serialize;

/// 変換結果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Parsed {
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub translator: String,
    /// 正規化 HTML（扉・本文・底本情報）
    pub html: String,
    /// ルビ・空白を除いた本文の文字数
    pub char_count: usize,
}

/// 画像（外字・挿絵）を相対パスから取得する関数。戻り値は data: URI
pub type ImageResolver<'a> = dyn FnMut(&str) -> Option<String> + 'a;

pub fn escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    escape(s, &mut o);
    o
}

/// 二倍の踊り字（／＼・／″＼）を Unicode の縦書き用文字に
pub fn replace_odoriji(s: &str) -> String {
    s.replace("／″＼", "〴〵").replace("／＼", "〳〵")
}

/// 全角数字を半角に
pub fn to_ascii_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap(),
            _ => c,
        })
        .collect()
}

pub fn count_chars(s: &str) -> usize {
    s.chars().filter(|c| !c.is_whitespace()).count()
}

/// 傍点の種類（テキスト注記名 → CSS クラス）
pub fn emphasis_class(name: &str) -> Option<&'static str> {
    Some(match name {
        "傍点" | "sesame_dot" => "e-sesame",
        "白ゴマ傍点" | "white_sesame_dot" => "e-wsesame",
        "丸傍点" | "black_circle" => "e-circle",
        "白丸傍点" | "white_circle" => "e-wcircle",
        "黒三角傍点" | "black_up-pointing_triangle" => "e-triangle",
        "白三角傍点" | "white_up-pointing_triangle" => "e-wtriangle",
        "二重丸傍点" | "bullseye" => "e-bullseye",
        "蛇の目傍点" | "fisheye" => "e-fisheye",
        "ばつ傍点" | "saltire" => "e-saltire",
        _ => return None,
    })
}

/// 傍線の種類
pub fn line_class(name: &str) -> Option<&'static str> {
    Some(match name {
        "傍線" | "underline_solid" | "overline_solid" => "ul-solid",
        "二重傍線" | "underline_double" | "overline_double" => "ul-double",
        "鎖線" | "underline_dotted" | "overline_dotted" => "ul-dotted",
        "破線" | "underline_dashed" | "overline_dashed" => "ul-dashed",
        "波線" | "underline_wave" | "overline_wave" => "ul-wave",
        _ => return None,
    })
}

/// 改ページ類の注記か
pub fn is_page_break(note: &str) -> bool {
    matches!(note, "改ページ" | "改丁" | "改段" | "改見開き")
}

/// 扉と底本情報を付けて最終的な HTML を組み立てる
pub fn assemble(title: &str, subtitle: &str, author: &str, translator: &str, body: &str, biblio: &str) -> String {
    let mut o = String::with_capacity(body.len() + biblio.len() + 512);
    o.push_str("<h1 class=\"book-title\">");
    escape(title, &mut o);
    if !subtitle.is_empty() {
        o.push_str("<span class=\"book-subtitle\">");
        escape(subtitle, &mut o);
        o.push_str("</span>");
    }
    o.push_str("<span class=\"book-author\">");
    escape(author, &mut o);
    if !translator.is_empty() {
        o.push_str("　");
        escape(translator, &mut o);
    }
    o.push_str("</span></h1><div class=\"pagebreak\"></div>");
    o.push_str(body);
    if !biblio.is_empty() {
        o.push_str("<div class=\"pagebreak\"></div><section class=\"biblio\">");
        o.push_str(biblio);
        o.push_str("</section>");
    }
    o
}
