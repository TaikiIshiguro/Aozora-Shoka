//! 青空文庫の XHTML（図書カードからリンクされた .html）を正規化 HTML に変換する。

use super::{Parsed, assemble, count_chars, emphasis_class, esc, escape, gaiji, is_page_break, line_class, ImageResolver};
use regex_lite::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use std::sync::LazyLock;

/// バイト列を文字列に（XML宣言/meta の charset を見る。既定は Shift_JIS）
pub fn decode(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
    let utf8 = head.contains("utf-8") || bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    if utf8 {
        let (s, _, _) = encoding_rs::UTF_8.decode(bytes);
        s.into_owned()
    } else {
        let (s, _, _) = encoding_rs::SHIFT_JIS.decode(bytes);
        s.into_owned()
    }
}

static GAIJI_SRC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([12])-(\d{1,2})-(\d{1,2})\.png$").unwrap());
static NUM_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"_(\d+)$").unwrap());

fn sel(s: &str) -> Selector {
    Selector::parse(s).unwrap()
}

struct Conv<'r, 'a> {
    out: String,
    line: String,
    chars: usize,
    /// 改ページ直後の改行は空行にしない
    after_break: bool,
    res: &'r mut ImageResolver<'a>,
}

impl Conv<'_, '_> {
    /// 行を確定する。`br` = 改行による確定（空行も1行として出す）
    fn flush(&mut self, br: bool) {
        if self.line.trim().is_empty() {
            if br && !std::mem::take(&mut self.after_break) {
                self.out.push_str("<p><br></p>");
            }
            self.line.clear();
            return;
        }
        self.after_break = false;
        self.out.push_str("<p>");
        self.out.push_str(&self.line);
        self.out.push_str("</p>");
        self.line.clear();
    }

    fn children(&mut self, el: ElementRef) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => {
                    let s: String = t.chars().filter(|&c| c != '\n' && c != '\r').collect();
                    let s = super::replace_odoriji(&s);
                    self.chars += count_chars(&s);
                    escape(&s, &mut self.line);
                }
                Node::Element(_) => {
                    if let Some(e) = ElementRef::wrap(child) {
                        self.element(e);
                    }
                }
                _ => {}
            }
        }
    }

    /// 子要素をインラインとして別バッファに変換
    fn capture(&mut self, el: ElementRef) -> String {
        let saved = std::mem::take(&mut self.line);
        self.children(el);
        std::mem::replace(&mut self.line, saved)
    }

    fn wrap(&mut self, el: ElementRef, open: &str, close: &str) {
        self.line.push_str(open);
        self.children(el);
        self.line.push_str(close);
    }

    fn element(&mut self, el: ElementRef) {
        let v = el.value();
        let name = v.name();
        let classes: Vec<&str> = v.classes().collect();
        let has = |c: &str| classes.iter().any(|x| *x == c);
        match name {
            "br" => self.flush(true),
            "rp" | "rt" | "script" | "style" => {}
            "ruby" => {
                let mut base = String::new();
                let mut rt = String::new();
                let saved = std::mem::take(&mut self.line);
                for child in el.children() {
                    match child.value() {
                        Node::Text(t) => {
                            let t = super::replace_odoriji(t);
                            self.chars += count_chars(&t);
                            escape(&t, &mut self.line);
                        }
                        Node::Element(e) => {
                            let ce = ElementRef::wrap(child).unwrap();
                            match e.name() {
                                "rt" => rt.push_str(&super::replace_odoriji(&ce.text().collect::<String>())),
                                "rp" => {}
                                "rb" => self.children(ce),
                                _ => self.element(ce),
                            }
                        }
                        _ => {}
                    }
                }
                base.push_str(&std::mem::replace(&mut self.line, saved));
                self.line.push_str("<ruby>");
                self.line.push_str(&base);
                self.line.push_str("<rt>");
                escape(&rt, &mut self.line);
                self.line.push_str("</rt></ruby>");
            }
            "img" => self.image(el, has("gaiji")),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = heading_level(&classes).unwrap_or(4);
                self.heading(el, level, "");
            }
            "div" => self.block(el, &classes),
            "em" => {
                let cls = classes.iter().find_map(|c| emphasis_class(c).map(|e| ("em", e)).or_else(|| line_class(c).map(|l| ("span", l))));
                match cls {
                    Some((tag, c)) => {
                        let (o, cl) = (format!("<{tag} class=\"{c}\">"), format!("</{tag}>"));
                        self.wrap(el, &o, &cl)
                    }
                    None => self.wrap(el, "<em class=\"e-sesame\">", "</em>"),
                }
            }
            "span" | "sub" | "sup" | "strong" | "b" | "i" => self.inline(el, name, &classes),
            _ => self.children(el),
        }
    }

    fn inline(&mut self, el: ElementRef, name: &str, classes: &[&str]) {
        let has = |c: &str| classes.iter().any(|x| *x == c);
        if has("notes") {
            let t: String = el.text().collect();
            let note = t.trim().trim_start_matches('［').trim_start_matches('＃').trim_end_matches('］');
            if is_page_break(note) {
                self.flush(false);
                self.out.push_str("<div class=\"pagebreak\"></div>");
                self.after_break = true;
            }
            return; // その他の入力者注は表示しない
        }
        for c in classes {
            if let Some(n) = c.strip_prefix("dai").and_then(|n| n.parse::<u32>().ok()) {
                let o = format!("<span class=\"big{}\">", n.min(6));
                return self.wrap(el, &o, "</span>");
            }
            if let Some(n) = c.strip_prefix("sho").and_then(|n| n.parse::<u32>().ok()) {
                let o = format!("<span class=\"small{}\">", n.min(6));
                return self.wrap(el, &o, "</span>");
            }
            if let Some(l) = line_class(c) {
                let o = format!("<span class=\"{l}\">");
                return self.wrap(el, &o, "</span>");
            }
            if let Some(e) = emphasis_class(c) {
                let o = format!("<em class=\"{e}\">");
                return self.wrap(el, &o, "</em>");
            }
        }
        let (o, c) = if has("futoji") || name == "b" || name == "strong" {
            ("<b>", "</b>")
        } else if has("shatai") || name == "i" {
            ("<i>", "</i>")
        } else if has("kaeriten") {
            ("<sub class=\"kaeriten\">", "</sub>")
        } else if has("okurigana") {
            ("<sup class=\"okurigana\">", "</sup>")
        } else if name == "sub" {
            ("<sub>", "</sub>")
        } else if name == "sup" {
            ("<sup>", "</sup>")
        } else if has("warichu") {
            ("<span class=\"warichu\">", "</span>")
        } else if has("keigakomi") {
            ("<span class=\"kei\">", "</span>")
        } else if has("tcy") || has("tatechuyoko") {
            ("<span class=\"tcy\">", "</span>")
        } else if has("caption") {
            ("<span class=\"caption\">", "</span>")
        } else {
            ("", "")
        };
        self.wrap(el, o, c);
    }

    fn image(&mut self, el: ElementRef, is_gaiji: bool) {
        let src = el.value().attr("src").unwrap_or("");
        let alt = el.value().attr("alt").unwrap_or("");
        if is_gaiji {
            self.chars += 1;
            let ch = GAIJI_SRC
                .captures(src)
                .and_then(|c| gaiji::from_men_ku_ten(c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?))
                .or_else(|| gaiji::from_description(alt));
            if let Some(ch) = ch {
                escape(&ch, &mut self.line);
            } else if let Some(data) = (self.res)(src) {
                self.line.push_str(&format!("<img class=\"gaiji\" src=\"{}\" alt=\"{}\">", esc(&data), esc(alt)));
            } else {
                self.line.push_str(&format!("<span class=\"gaiji-x\" title=\"{}\">※</span>", esc(alt)));
            }
            return;
        }
        if let Some(data) = (self.res)(src) {
            self.line.push_str(&format!("<img class=\"illust\" src=\"{}\" alt=\"{}\">", esc(&data), esc(alt)));
        }
    }

    fn heading(&mut self, el: ElementRef, level: u8, style: &str) {
        self.flush(false);
        let inner = self.capture(el);
        let style_attr = if style.is_empty() { String::new() } else { format!(" style=\"{style}\"") };
        self.out.push_str(&format!("<h{level}{style_attr}>{inner}</h{level}>"));
    }

    fn block(&mut self, el: ElementRef, classes: &[&str]) {
        self.flush(false);
        let style = block_style(el, classes);
        // 字下げ div の中身が見出しだけなら、見出しに字下げを付けて平らにする
        // （チャンク分割は最上位の見出しで行うため）
        let elems: Vec<ElementRef> = el.children().filter_map(ElementRef::wrap).filter(|e| e.value().name() != "br").collect();
        let only_text_ws = el.children().all(|c| match c.value() {
            Node::Text(t) => t.trim().is_empty(),
            _ => true,
        });
        if elems.len() == 1 && only_text_ws {
            if let Some(level) = heading_level(&elems[0].value().classes().collect::<Vec<_>>()) {
                if elems[0].value().name().starts_with('h') {
                    self.heading(elems[0], level, &style);
                    return;
                }
            }
        }
        let kei = classes.iter().any(|c| *c == "keigakomi");
        let cls = if kei { "kei" } else { "ind" };
        if style.is_empty() {
            self.out.push_str(&format!("<div class=\"{cls}\">"));
        } else {
            self.out.push_str(&format!("<div class=\"{cls}\" style=\"{style}\">"));
        }
        self.children(el);
        self.flush(false);
        self.out.push_str("</div>");
    }
}

fn heading_level(classes: &[&str]) -> Option<u8> {
    for c in classes {
        if c.ends_with("o-midashi") {
            return Some(2);
        }
        if c.ends_with("naka-midashi") {
            return Some(3);
        }
        if c.ends_with("ko-midashi") {
            return Some(4);
        }
    }
    None
}

/// 字下げ等の div の style を論理プロパティに変換（縦書きでも正しく効くように）
fn block_style(el: ElementRef, classes: &[&str]) -> String {
    let mut out = String::new();
    let style = el.value().attr("style").unwrap_or("");
    for decl in style.split(';') {
        let Some((k, v)) = decl.split_once(':') else { continue };
        let (k, v) = (k.trim(), v.trim());
        let valid = v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ' ');
        if !valid {
            continue;
        }
        match k {
            "margin-left" => out.push_str(&format!("margin-inline-start:{v};")),
            "margin-right" => out.push_str(&format!("margin-inline-end:{v};")),
            "text-indent" => out.push_str(&format!("text-indent:{v};")),
            "text-align" if v == "right" => out.push_str("text-align:end;"),
            "width" if classes.iter().any(|c| c.starts_with("jizume")) => out.push_str(&format!("max-inline-size:{v};")),
            _ => {}
        }
    }
    // style が無い場合はクラス名から
    if out.is_empty() {
        for c in classes {
            let n = NUM_SUFFIX.captures(c).and_then(|m| m[1].parse::<u32>().ok());
            if c.starts_with("jisage") {
                if let Some(n) = n {
                    out.push_str(&format!("margin-inline-start:{n}em;"));
                }
            } else if c.starts_with("chitsuki") {
                out.push_str("text-align:end;");
                if let Some(n) = n.filter(|n| *n > 0) {
                    out.push_str(&format!("margin-inline-end:{n}em;"));
                }
            }
        }
    }
    out
}

fn text_of(doc: &Html, s: &str) -> String {
    doc.select(&sel(s)).next().map(|e| e.text().collect::<String>().trim().to_string()).unwrap_or_default()
}

pub fn parse(src: &str, res: &mut ImageResolver) -> Parsed {
    let doc = Html::parse_document(src);
    let mut title = text_of(&doc, "h1.title");
    if title.is_empty() {
        title = doc
            .select(&sel("meta[name='DC.Title']"))
            .next()
            .and_then(|m| m.value().attr("content"))
            .unwrap_or("")
            .to_string();
    }
    let subtitle = text_of(&doc, "h2.subtitle");
    let mut author = text_of(&doc, "h2.author");
    if author.is_empty() {
        author = doc
            .select(&sel("meta[name='DC.Creator']"))
            .next()
            .and_then(|m| m.value().attr("content"))
            .unwrap_or("")
            .to_string();
    }
    let translator = text_of(&doc, "h2.translator");

    let mut conv = Conv { out: String::new(), line: String::new(), chars: 0, after_break: false, res };
    if let Some(main) = doc.select(&sel("div.main_text")).next() {
        conv.children(main);
        conv.flush(false);
    }
    let mut body = std::mem::take(&mut conv.out);
    let chars = conv.chars;
    // 冒頭・末尾の空行を除く
    while body.starts_with("<p><br></p>") {
        body.drain(..11);
    }
    while body.ends_with("<p><br></p>") {
        body.truncate(body.len() - 11);
    }

    let mut biblio = String::new();
    if let Some(b) = doc.select(&sel("div.bibliographical_information")).next() {
        conv.chars = 0;
        conv.children(b);
        conv.flush(false);
        biblio = conv.out.replace("<p><br></p>", "");
    }

    Parsed {
        html: assemble(&title, &subtitle, &author, &translator, &body, &biblio),
        title,
        subtitle,
        author,
        translator,
        char_count: chars,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(main: &str) -> Parsed {
        let src = format!(
            "<html><body><div class=\"metadata\"><h1 class=\"title\">題</h1><h2 class=\"author\">著者</h2></div>\
             <div class=\"main_text\">{main}</div><div class=\"bibliographical_information\">底本：本<br />入力：人<br /></div></body></html>"
        );
        let mut res = |_: &str| None;
        parse(&src, &mut res)
    }

    fn body(main: &str) -> String {
        let p = conv(main);
        let start = p.html.find("</h1><div class=\"pagebreak\"></div>").unwrap() + "</h1><div class=\"pagebreak\"></div>".len();
        let end = p.html.find("<div class=\"pagebreak\"></div><section").unwrap();
        p.html[start..end].to_string()
    }

    #[test]
    fn basics() {
        let p = conv("<br />\n　<ruby><rb>或日</rb><rp>（</rp><rt>あるひ</rt><rp>）</rp></ruby>の暮方<br />\n<br />\n次<br />\n");
        assert_eq!(p.title, "題");
        assert_eq!(p.author, "著者");
        assert!(p.html.contains("<p>　<ruby>或日<rt>あるひ</rt></ruby>の暮方</p><p><br></p><p>次</p>"));
        assert!(p.html.contains("<section class=\"biblio\"><p>底本：本</p><p>入力：人</p></section>"));
        assert_eq!(p.char_count, 6);
    }

    #[test]
    fn headings_and_blocks() {
        assert_eq!(
            body("<div class=\"jisage_5\" style=\"margin-left: 5em\"><h4 class=\"naka-midashi\"><a class=\"midashi_anchor\" id=\"m1\">一</a></h4></div>"),
            "<h3 style=\"margin-inline-start:5em;\">一</h3>"
        );
        assert_eq!(
            body("<div class=\"burasage\" style=\"margin-left: 4em; text-indent: -3em;\">行</div>"),
            "<div class=\"ind\" style=\"margin-inline-start:4em;text-indent:-3em;\"><p>行</p></div>"
        );
        assert_eq!(
            body("<div class=\"chitsuki_2\" style=\"text-align:right; margin-right: 2em\">署名</div>"),
            "<div class=\"ind\" style=\"text-align:end;margin-inline-end:2em;\"><p>署名</p></div>"
        );
        assert_eq!(body("前<br /><span class=\"notes\">［＃改ページ］</span><br />後"), "<p>前</p><div class=\"pagebreak\"></div><p>後</p>");
    }

    #[test]
    fn inline_and_gaiji() {
        assert_eq!(body("<em class=\"sesame_dot\">強</em>"), "<p><em class=\"e-sesame\">強</em></p>");
        assert_eq!(body("<span class=\"futoji\">太</span><span class=\"dai2\" style=\"font-size: x-large;\">大</span>"), "<p><b>太</b><span class=\"big2\">大</span></p>");
        assert_eq!(
            body("<img src=\"../../../gaiji/2-12/2-12-93.png\" alt=\"※(「てへん＋丑」、第4水準2-12-93)\" class=\"gaiji\" />ぢ"),
            "<p>扭ぢ</p>"
        );
        assert!(body("<img src=\"x.png\" alt=\"※(「謎」)\" class=\"gaiji\" />").contains("gaiji-x"));
        assert_eq!(body("甍<span class=\"notes\">［＃「甍の」は底本では「薨の」］</span>先"), "<p>甍先</p>");
    }
}
