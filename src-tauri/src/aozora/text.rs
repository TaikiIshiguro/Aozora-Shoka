//! 青空文庫の注記付きテキスト（`.txt`）を正規化 HTML に変換する。
//!
//! 対応: ルビ（｜《》）、外字（※［＃…］）、踊り字（／＼）、前方参照注記（［＃「…」に傍点］等）、
//! 対の注記（［＃傍点］…［＃傍点終わり］等）、字下げ・地付き・字上げ（行／ブロック）、
//! 見出し、改ページ、挿絵。未対応の注記は取り除く。

use super::{replace_odoriji, Parsed, assemble, count_chars, emphasis_class, esc, escape, gaiji, is_page_break, line_class, to_ascii_digits, ImageResolver};
use regex_lite::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone)]
enum Atom {
    Ch(char),
    /// 外字・画像など（ルビの親文字としては漢字扱い）
    Raw { html: String, text: String },
    Ruby { base: Vec<Atom>, rt: String },
    Open(String),
    Close(String),
    /// ｜（ルビの親文字の開始位置）
    RubyStart,
}

#[derive(Default, Clone)]
struct SegStyle {
    indent: Option<u32>,
    end: Option<u32>,
    heading: Option<u8>,
}

struct Segment {
    atoms: Vec<Atom>,
    style: SegStyle,
}

#[derive(PartialEq, Clone, Copy)]
enum Class {
    Kanji,
    Hira,
    Kata,
    Wide,
    Alnum,
    Other,
}

fn class_of(c: char) -> Class {
    match c {
        '々' | '〆' | '〇' | 'ヶ' | '〻' | '仝' | '〓' => Class::Kanji,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}' => Class::Kanji,
        '\u{3041}'..='\u{309F}' => Class::Hira,
        '\u{30A1}'..='\u{30FA}' | 'ー' | 'ヽ' | 'ヾ' | '\u{FF66}'..='\u{FF9F}' => Class::Kata,
        '\u{FF10}'..='\u{FF19}' | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}' => Class::Wide,
        c if c.is_ascii_alphanumeric() || ('\u{0370}'..='\u{04FF}').contains(&c) || ('\u{00C0}'..='\u{024F}').contains(&c) => Class::Alnum,
        _ => Class::Other,
    }
}

fn atom_text(a: &Atom, out: &mut String) {
    match a {
        Atom::Ch(c) => out.push(*c),
        Atom::Raw { text, .. } => out.push_str(text),
        Atom::Ruby { base, .. } => base.iter().for_each(|b| atom_text(b, out)),
        _ => {}
    }
}

fn atoms_html(atoms: &[Atom], out: &mut String) {
    for a in atoms {
        match a {
            Atom::Ch(c) => match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(*c),
            },
            Atom::Raw { html, .. } => out.push_str(html),
            Atom::Ruby { base, rt } => {
                out.push_str("<ruby>");
                atoms_html(base, out);
                out.push_str("<rt>");
                escape(rt, out);
                out.push_str("</rt></ruby>");
            }
            Atom::Open(s) | Atom::Close(s) => out.push_str(s),
            Atom::RubyStart => {}
        }
    }
}

/// 注記の対応する ］ の位置（入れ子に対応）。`start` は ［ の位置
fn find_close(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, &c) in chars.iter().enumerate().skip(start) {
        match c {
            '［' => depth += 1,
            '］' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn gaiji_atom(desc: &str) -> Atom {
    match gaiji::from_description(desc) {
        Some(s) => Atom::Raw { html: esc(&s), text: s },
        None => {
            let d = desc.trim_start_matches('＃');
            Atom::Raw {
                html: format!("<span class=\"gaiji-x\" title=\"{}\">※</span>", esc(d)),
                text: "※".into(),
            }
        }
    }
}

/// ルビ文字列（外字を変換し、その他の注記を除く）
fn ruby_text(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '※' && chars.get(i + 1) == Some(&'［') && chars.get(i + 2) == Some(&'＃') {
            if let Some(end) = find_close(&chars, i + 1) {
                let desc: String = chars[i + 3..end].iter().collect();
                match gaiji::from_description(&desc) {
                    Some(g) => out.push_str(&g),
                    None => out.push('※'),
                }
                i = end + 1;
                continue;
            }
        }
        if c == '［' && chars.get(i + 1) == Some(&'＃') {
            if let Some(end) = find_close(&chars, i) {
                i = end + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn make_ruby(atoms: &mut Vec<Atom>, rt: String) {
    if let Some(p) = atoms.iter().rposition(|a| matches!(a, Atom::RubyStart)) {
        let mut base: Vec<Atom> = atoms.drain(p..).collect();
        base.remove(0);
        atoms.push(Atom::Ruby { base, rt });
        return;
    }
    let mut start = atoms.len();
    let mut cls: Option<Class> = None;
    while start > 0 {
        let c = match &atoms[start - 1] {
            Atom::Ch(ch) => class_of(*ch),
            Atom::Raw { .. } => Class::Kanji,
            _ => break,
        };
        if c == Class::Other && cls.is_some() {
            break;
        }
        match cls {
            None => cls = Some(c),
            Some(k) if k != c => break,
            _ => {}
        }
        start -= 1;
        if c == Class::Other {
            break; // 記号は1文字だけ
        }
    }
    if start == atoms.len() {
        // 親文字がない（行頭など）→ 括弧ごと本文として残す
        atoms.push(Atom::Ch('《'));
        atoms.extend(rt.chars().map(Atom::Ch));
        atoms.push(Atom::Ch('》'));
        return;
    }
    let base: Vec<Atom> = atoms.drain(start..).collect();
    atoms.push(Atom::Ruby { base, rt });
}

/// 前方参照: 直前の本文から target を探し、開始・終了タグで囲む
fn wrap_back(atoms: &mut Vec<Atom>, target: &str, open: String, close: String) -> bool {
    // (原子の添字, 文字, 外字か)
    let mut units: Vec<(usize, char, bool)> = Vec::new();
    for (i, a) in atoms.iter().enumerate() {
        let mut t = String::new();
        atom_text(a, &mut t);
        let raw = matches!(a, Atom::Raw { .. });
        for c in t.chars() {
            units.push((i, c, raw));
        }
    }
    let tgt: Vec<char> = target.chars().collect();
    if tgt.is_empty() || tgt.len() > units.len() {
        return false;
    }
    for s in (0..=units.len() - tgt.len()).rev() {
        let ok = tgt.iter().enumerate().all(|(k, &tc)| {
            let (_, uc, raw) = units[s + k];
            uc == tc || (tc == '※' && raw)
        });
        if ok {
            let first = units[s].0;
            let last = units[s + tgt.len() - 1].0;
            atoms.insert(last + 1, Atom::Close(close));
            atoms.insert(first, Atom::Open(open));
            return true;
        }
    }
    false
}

fn heading_level(name: &str) -> Option<u8> {
    let n = name.trim_start_matches("同行").trim_start_matches("窓");
    match n {
        "大見出し" => Some(2),
        "中見出し" => Some(3),
        "小見出し" => Some(4),
        _ => None,
    }
}

/// 注記名 → (開始タグ, 終了タグ)
fn inline_tags(kind: &str) -> Option<(String, String)> {
    let k = kind.trim_start_matches("左に");
    if let Some(c) = emphasis_class(k) {
        return Some((format!("<em class=\"{c}\">"), "</em>".into()));
    }
    if let Some(c) = line_class(k) {
        return Some((format!("<span class=\"{c}\">"), "</span>".into()));
    }
    static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d)段階(大きな|小さな)文字$").unwrap());
    if let Some(c) = SIZE.captures(k) {
        let n: u32 = c[1].parse().unwrap_or(1).min(6);
        let cls = if &c[2] == "大きな" { "big" } else { "small" };
        return Some((format!("<span class=\"{cls}{n}\">"), "</span>".into()));
    }
    let (o, c) = match k {
        "太字" => ("<b>", "</b>"),
        "斜体" => ("<i>", "</i>"),
        "縦中横" => ("<span class=\"tcy\">", "</span>"),
        "上付き小文字" | "行右小書き" => ("<sup>", "</sup>"),
        "下付き小文字" | "行左小書き" => ("<sub>", "</sub>"),
        "割り注" => ("<span class=\"warichu\">", "</span>"),
        "罫囲み" => ("<span class=\"kei\">", "</span>"),
        "キャプション" => ("<span class=\"caption\">", "</span>"),
        "横組み" => ("<span class=\"yoko\">", "</span>"),
        _ => return None,
    };
    Some((o.into(), c.into()))
}

static R_CHUKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^「(.+?)」に「(.+)」の注記$").unwrap());
static R_LEFT_RUBY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^「(.+?)」の左に「(.+)」の(ルビ|注記)$").unwrap());
static R_MAMA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^「(.+)」はママ$").unwrap());
static R_FWD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^「(.+)」(?:は|に|の)(.+)$").unwrap());
static R_INDENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:天から)?(\d+)字下げ$").unwrap());
static R_AGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^地から(\d+)字上げ$").unwrap());
static R_IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"（([^（）、]+?\.(?:png|PNG|jpg|JPG|jpeg|JPEG|gif|GIF))").unwrap());

struct LineParser<'r, 'a> {
    segs: Vec<Segment>,
    /// 対の注記の開始（注記名, 終了タグ）
    open: Vec<(String, String)>,
    page_break: bool,
    res: &'r mut ImageResolver<'a>,
}

impl LineParser<'_, '_> {
    fn atoms(&mut self) -> &mut Vec<Atom> {
        &mut self.segs.last_mut().unwrap().atoms
    }

    fn seg_text(&self) -> String {
        let mut t = String::new();
        for a in &self.segs.last().unwrap().atoms {
            atom_text(a, &mut t);
        }
        t
    }

    fn new_segment(&mut self, style: SegStyle) {
        if self.segs.last().is_some_and(|s| s.atoms.is_empty()) {
            self.segs.last_mut().unwrap().style = style;
        } else {
            self.close_all();
            self.segs.push(Segment { atoms: Vec::new(), style });
        }
    }

    fn close_all(&mut self) {
        while let Some((_, close)) = self.open.pop() {
            self.atoms().push(Atom::Close(close));
        }
    }

    fn note(&mut self, note: &str) {
        let note = to_ascii_digits(note);
        let note = note.as_str();
        if is_page_break(note) {
            self.page_break = true;
            return;
        }
        if note.contains("底本では") || R_LEFT_RUBY.is_match(note) {
            return;
        }
        if let Some(c) = R_CHUKI.captures(note) {
            let rt = esc(&c[2]);
            wrap_back(self.atoms(), &c[1], "<ruby>".into(), format!("<rt>{rt}</rt></ruby>"));
            return;
        }
        if let Some(c) = R_MAMA.captures(note) {
            wrap_back(self.atoms(), &c[1], "<ruby>".into(), "<rt>ママ</rt></ruby>".into());
            return;
        }
        if note.contains("入る") {
            if let Some(c) = R_IMG.captures(note) {
                if let Some(src) = (self.res)(&c[1]) {
                    let html = format!("<img class=\"illust\" src=\"{}\" alt=\"挿絵\">", esc(&src));
                    self.atoms().push(Atom::Raw { html, text: String::new() });
                }
            }
            return;
        }
        if let Some(c) = R_FWD.captures(note) {
            let (target, kind) = (c[1].to_string(), c[2].to_string());
            if let Some(level) = heading_level(&kind) {
                let whole = self.seg_text().trim_matches(|c: char| c.is_whitespace()).to_string();
                if whole == target && !kind.starts_with("同行") && !kind.starts_with("窓") {
                    self.segs.last_mut().unwrap().style.heading = Some(level);
                } else {
                    wrap_back(self.atoms(), &target, format!("<span class=\"h-inline h{level}\">"), "</span>".into());
                }
                return;
            }
            if let Some((o, cl)) = inline_tags(&kind) {
                wrap_back(self.atoms(), &target, o, cl);
            }
            return;
        }
        // 行頭・行中の字下げ / 地付き / 字上げ
        if let Some(c) = R_INDENT.captures(note) {
            let n = c[1].parse().unwrap_or(0);
            let mut st = self.segs.last().unwrap().style.clone();
            st.indent = Some(n);
            self.new_segment(st);
            return;
        }
        if note == "地付き" {
            self.new_segment(SegStyle { end: Some(0), ..Default::default() });
            return;
        }
        if let Some(c) = R_AGE.captures(note) {
            self.new_segment(SegStyle { end: Some(c[1].parse().unwrap_or(0)), ..Default::default() });
            return;
        }
        // 対の注記
        if let Some(base) = note.strip_suffix("終わり") {
            let base = base.trim_start_matches("ここで");
            if let Some(i) = self.open.iter().rposition(|(k, _)| k.contains(base) || base.contains(k.as_str())) {
                let (_, close) = self.open.remove(i);
                self.atoms().push(Atom::Close(close));
            } else if heading_level(base).is_some() {
                // 見出しの対注記は open に積まない（行全体を見出しにする）
            }
            return;
        }
        if let Some(level) = heading_level(note) {
            if self.seg_text().trim().is_empty() && !note.starts_with("同行") && !note.starts_with("窓") {
                self.segs.last_mut().unwrap().style.heading = Some(level);
            } else {
                self.atoms().push(Atom::Open(format!("<span class=\"h-inline h{level}\">")));
                self.open.push((note.to_string(), "</span>".into()));
            }
            return;
        }
        if let Some((o, cl)) = inline_tags(note) {
            self.atoms().push(Atom::Open(o));
            self.open.push((note.to_string(), cl));
        }
        // それ以外の注記は捨てる
    }

    fn parse(&mut self, line: &str) {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            match c {
                '｜' => self.atoms().push(Atom::RubyStart),
                '《' => {
                    if let Some(end) = chars[i + 1..].iter().position(|&c| c == '》') {
                        let rt: String = chars[i + 1..i + 1 + end].iter().collect();
                        let rt = ruby_text(&rt);
                        make_ruby(self.atoms(), rt);
                        i += end + 2;
                        continue;
                    }
                    self.atoms().push(Atom::Ch(c));
                }
                '※' if chars.get(i + 1) == Some(&'［') && chars.get(i + 2) == Some(&'＃') => {
                    if let Some(end) = find_close(&chars, i + 1) {
                        let desc: String = chars[i + 3..end].iter().collect();
                        let a = gaiji_atom(&desc);
                        self.atoms().push(a);
                        i = end + 1;
                        continue;
                    }
                    self.atoms().push(Atom::Ch(c));
                }
                '［' if chars.get(i + 1) == Some(&'＃') => {
                    if let Some(end) = find_close(&chars, i) {
                        let note: String = chars[i + 2..end].iter().collect();
                        self.note(&note);
                        i = end + 1;
                        continue;
                    }
                    self.atoms().push(Atom::Ch(c));
                }
                _ => self.atoms().push(Atom::Ch(c)),
            }
            i += 1;
        }
        self.close_all();
    }
}


#[derive(Clone)]
enum BlockKind {
    Indent,
    Align,
    Jizume,
    Kei,
    Size,
    Bold,
    Italic,
}

struct Body<'r, 'a> {
    out: String,
    blocks: Vec<(BlockKind, &'static str)>,
    /// ［＃ここから中見出し］〜 の行を集めている途中
    heading_lines: Option<(u8, Vec<String>)>,
    chars: usize,
    res: &'r mut ImageResolver<'a>,
}

static B_INDENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ここから(\d+)字下げ(?:、折り返して(\d+)字下げ)?$").unwrap());
static B_TENTSUKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ここから改行天付き、折り返して(\d+)字下げ$").unwrap());
static B_AGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ここから地から(\d+)字上げ$").unwrap());
static B_JIZUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ここから(\d+)字詰め$").unwrap());
static B_SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ここから(\d)段階(大きな|小さな)文字$").unwrap());
static B_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ここから((?:同行|窓)?(?:大|中|小)見出し)$").unwrap());

impl Body<'_, '_> {
    fn push_block(&mut self, kind: BlockKind, open: String) {
        self.out.push_str(&open);
        self.blocks.push((kind, "</div>"));
    }

    fn pop_block(&mut self, pred: impl Fn(&BlockKind) -> bool) {
        if let Some(i) = self.blocks.iter().rposition(|(k, _)| pred(k)) {
            // 内側のブロックも含めて閉じる
            while self.blocks.len() > i {
                let (_, close) = self.blocks.pop().unwrap();
                self.out.push_str(close);
            }
        }
    }

    /// 1行が「［＃…］」だけならブロック注記として処理する。処理したら true
    fn block_note(&mut self, line: &str) -> bool {
        let t = line.trim();
        if !(t.starts_with("［＃") && t.ends_with('］')) {
            return false;
        }
        let chars: Vec<char> = t.chars().collect();
        if find_close(&chars, 0) != Some(chars.len() - 1) {
            return false;
        }
        let note = to_ascii_digits(&chars[2..chars.len() - 1].iter().collect::<String>());
        let n = note.as_str();
        if is_page_break(n) {
            self.out.push_str("<div class=\"pagebreak\"></div>");
        } else if let Some(c) = B_INDENT.captures(n) {
            let first: i32 = c[1].parse().unwrap_or(0);
            let wrap: i32 = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(first);
            self.push_block(BlockKind::Indent, format!("<div class=\"ind\" style=\"margin-inline-start:{wrap}em;text-indent:{}em\">", first - wrap));
        } else if let Some(c) = B_TENTSUKI.captures(n) {
            let wrap: i32 = c[1].parse().unwrap_or(0);
            self.push_block(BlockKind::Indent, format!("<div class=\"ind\" style=\"margin-inline-start:{wrap}em;text-indent:-{wrap}em\">"));
        } else if n == "ここで字下げ終わり" {
            self.pop_block(|k| matches!(k, BlockKind::Indent));
        } else if n == "ここから地付き" {
            self.push_block(BlockKind::Align, "<div class=\"ind\" style=\"text-align:end\">".into());
        } else if let Some(c) = B_AGE.captures(n) {
            self.push_block(BlockKind::Align, format!("<div class=\"ind\" style=\"text-align:end;margin-inline-end:{}em\">", &c[1]));
        } else if n == "ここで地付き終わり" || n == "ここで字上げ終わり" {
            self.pop_block(|k| matches!(k, BlockKind::Align));
        } else if let Some(c) = B_JIZUME.captures(n) {
            self.push_block(BlockKind::Jizume, format!("<div class=\"ind\" style=\"max-inline-size:{}em\">", &c[1]));
        } else if n == "ここで字詰め終わり" {
            self.pop_block(|k| matches!(k, BlockKind::Jizume));
        } else if n == "ここから罫囲み" {
            self.push_block(BlockKind::Kei, "<div class=\"kei\">".into());
        } else if n == "ここで罫囲み終わり" {
            self.pop_block(|k| matches!(k, BlockKind::Kei));
        } else if let Some(c) = B_SIZE.captures(n) {
            let cls = if &c[2] == "大きな" { "big" } else { "small" };
            self.push_block(BlockKind::Size, format!("<div class=\"{cls}{}\">", &c[1]));
        } else if n == "ここで大きな文字終わり" || n == "ここで小さな文字終わり" {
            self.pop_block(|k| matches!(k, BlockKind::Size));
        } else if n == "ここから太字" {
            self.push_block(BlockKind::Bold, "<div style=\"font-weight:bold\">".into());
        } else if n == "ここで太字終わり" {
            self.pop_block(|k| matches!(k, BlockKind::Bold));
        } else if n == "ここから斜体" {
            self.push_block(BlockKind::Italic, "<div style=\"font-style:italic\">".into());
        } else if n == "ここで斜体終わり" {
            self.pop_block(|k| matches!(k, BlockKind::Italic));
        } else if let Some(c) = B_HEAD.captures(n) {
            self.heading_lines = Some((heading_level(&c[1]).unwrap_or(3), Vec::new()));
        } else if n.starts_with("ここで") && n.ends_with("見出し終わり") {
            if let Some((level, lines)) = self.heading_lines.take() {
                self.out.push_str(&format!("<h{level}>{}</h{level}>", lines.join("<br>")));
            }
        } else if n.starts_with("ここから") || n.starts_with("ここで") || n == "ページの左右中央" {
            // 横組み・左右中央などは無視
        } else {
            return false; // 挿絵など、行内として処理
        }
        true
    }

    fn line(&mut self, line: &str) {
        if self.block_note(line) {
            return;
        }
        let mut lp = LineParser {
            segs: vec![Segment { atoms: Vec::new(), style: SegStyle::default() }],
            open: Vec::new(),
            page_break: false,
            res: &mut *self.res,
        };
        lp.parse(line);
        let page_break = lp.page_break;
        let segs = lp.segs;

        let only_break = page_break && segs.iter().all(|s| s.atoms.is_empty());
        if only_break {
            self.out.push_str("<div class=\"pagebreak\"></div>");
            return;
        }
        for seg in &segs {
            let mut text = String::new();
            for a in &seg.atoms {
                atom_text(a, &mut text);
            }
            self.chars += count_chars(&text);
            let mut inner = String::new();
            atoms_html(&seg.atoms, &mut inner);

            if let Some((_, lines)) = self.heading_lines.as_mut() {
                lines.push(inner);
                continue;
            }
            let mut style = String::new();
            if let Some(n) = seg.style.indent {
                style.push_str(&format!("margin-inline-start:{n}em;"));
            }
            if let Some(n) = seg.style.end {
                style.push_str("text-align:end;");
                if n > 0 {
                    style.push_str(&format!("margin-inline-end:{n}em;"));
                }
            }
            let style_attr = if style.is_empty() { String::new() } else { format!(" style=\"{style}\"") };
            match seg.style.heading {
                Some(l) => self.out.push_str(&format!("<h{l}{style_attr}>{inner}</h{l}>")),
                None if inner.trim().is_empty() && segs.len() == 1 => self.out.push_str("<p><br></p>"),
                None if inner.is_empty() => {}
                None => self.out.push_str(&format!("<p{style_attr}>{inner}</p>")),
            }
        }
        if page_break {
            self.out.push_str("<div class=\"pagebreak\"></div>");
        }
    }

    fn finish(mut self) -> (String, usize) {
        self.pop_block(|_| true);
        (self.out, self.chars)
    }
}

/// 注記付きテキストを変換する
pub fn parse(src: &str, res: &mut ImageResolver) -> Parsed {
    let src = src.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let src = replace_odoriji(&src);
    let lines: Vec<&str> = src.split('\n').collect();

    // 表題部（最初の空行まで）
    let mut i = 0;
    let mut header: Vec<String> = Vec::new();
    while i < lines.len() && !lines[i].trim().is_empty() {
        header.push(strip_notes(lines[i].trim()));
        i += 1;
    }
    let title = header.first().cloned().unwrap_or_default();
    let (mut author, mut translator, mut subtitle) = (String::new(), String::new(), String::new());
    if header.len() >= 2 {
        let last = header[header.len() - 1].clone();
        let mut rest_end = header.len() - 1;
        if last.ends_with('訳') || last.contains("訳・") || last.ends_with("編") || last.ends_with("校訂") {
            translator = last;
            if header.len() >= 3 {
                author = header[header.len() - 2].clone();
                rest_end -= 1;
            }
        } else {
            author = last;
        }
        subtitle = header[1..rest_end].join("　");
    }

    // 【テキスト中に現れる記号について】の囲みを飛ばす
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }
    if i < lines.len() && lines[i].starts_with("-----") {
        i += 1;
        while i < lines.len() && !lines[i].starts_with("-----") {
            i += 1;
        }
        i += 1;
    }

    let mut body = Body { out: String::new(), blocks: Vec::new(), heading_lines: None, chars: 0, res };
    let mut biblio = String::new();
    let mut in_biblio = false;
    let mut leading = true;
    for line in &lines[i.min(lines.len())..] {
        if !in_biblio && (line.starts_with("底本：") || line.starts_with("底本:")) {
            in_biblio = true;
        }
        if in_biblio {
            let t = strip_notes(line);
            if t.trim().is_empty() {
                continue;
            }
            biblio.push_str("<p>");
            escape(&t, &mut biblio);
            biblio.push_str("</p>");
            continue;
        }
        if leading && line.trim().is_empty() {
            continue; // 本文冒頭の空行
        }
        leading = false;
        body.line(line);
    }
    let (mut html, chars) = body.finish();
    while html.ends_with("<p><br></p>") {
        html.truncate(html.len() - "<p><br></p>".len());
    }
    Parsed {
        html: assemble(&title, &subtitle, &author, &translator, &html, &biblio),
        title,
        subtitle,
        author,
        translator,
        char_count: chars,
    }
}

/// 表題・底本情報用: 外字は文字に、その他の注記は除去
fn strip_notes(s: &str) -> String {
    ruby_text(s).replace('｜', "").chars().collect::<String>().split('《').map(|p| p.split('》').last().unwrap_or("")).collect::<Vec<_>>().join("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(src: &str) -> Parsed {
        let mut res = |_: &str| None;
        parse(src, &mut res)
    }

    fn body(src: &str) -> String {
        let p = conv(&format!("題\n著者\n\n{src}"));
        let start = p.html.find("<div class=\"pagebreak\"></div>").unwrap() + "<div class=\"pagebreak\"></div>".len();
        p.html[start..].to_string()
    }

    #[test]
    fn header() {
        let p = conv("羅生門\n芥川龍之介\n\n-------\n記号\n-------\n\n本文\n\n底本：「全集」\n入力：誰か\n");
        assert_eq!(p.title, "羅生門");
        assert_eq!(p.author, "芥川龍之介");
        assert!(p.html.contains("<p>本文</p>"));
        assert!(p.html.contains("<section class=\"biblio\"><p>底本：「全集」</p><p>入力：誰か</p></section>"));
        assert_eq!(p.char_count, 2);
        let t = conv("題\n副題\n著者\n訳者訳\n\n本文");
        assert_eq!((t.subtitle.as_str(), t.author.as_str(), t.translator.as_str()), ("副題", "著者", "訳者訳"));
    }

    #[test]
    fn ruby() {
        assert_eq!(body("或日《あるひ》の暮方"), "<p><ruby>或日<rt>あるひ</rt></ruby>の暮方</p>");
        assert_eq!(body("所々｜丹塗《にぬり》の"), "<p>所々<ruby>丹塗<rt>にぬり</rt></ruby>の</p>");
        assert_eq!(body("あのカタカナ《かたかな》"), "<p>あの<ruby>カタカナ<rt>かたかな</rt></ruby></p>");
        assert_eq!(body("蟋蟀《きり／″＼す》"), "<p><ruby>蟋蟀<rt>きり〴〵す</rt></ruby></p>");
    }

    #[test]
    fn gaiji_and_notes() {
        assert_eq!(body("※［＃「てへん＋丑」、第4水準2-12-93］ぢ"), "<p>扭ぢ</p>");
        assert_eq!(body("※［＃「てへん＋丑」、第4水準2-12-93］《ね》ぢ"), "<p><ruby>扭<rt>ね</rt></ruby>ぢ</p>");
        assert!(body("※［＃「不明な字」］").contains("gaiji-x"));
        assert_eq!(body("甍《いらか》［＃「甍の」は底本では「薨の」］先"), "<p><ruby>甍<rt>いらか</rt></ruby>先</p>");
    }

    #[test]
    fn forward_refs() {
        assert_eq!(body("それは空の色［＃「空の色」に傍点］だ"), "<p>それは<em class=\"e-sesame\">空の色</em>だ</p>");
        assert_eq!(body("西暦12［＃「12」は縦中横］年"), "<p>西暦<span class=\"tcy\">12</span>年</p>");
        assert_eq!(body("漢字《かんじ》だ［＃「漢字だ」に傍線］"), "<p><span class=\"ul-solid\"><ruby>漢字<rt>かんじ</rt></ruby>だ</span></p>");
        assert_eq!(body("［＃５字下げ］一［＃「一」は中見出し］"), "<h3 style=\"margin-inline-start:5em;\">一</h3>");
        assert_eq!(body("［＃傍点］強く［＃傍点終わり］言う"), "<p><em class=\"e-sesame\">強く</em>言う</p>");
        assert_eq!(body("［＃中見出し］第二章［＃中見出し終わり］"), "<h3>第二章</h3>");
        assert_eq!(body("ママ文字［＃「ママ文字」はママ］"), "<p><ruby>ママ文字<rt>ママ</rt></ruby></p>");
    }

    #[test]
    fn blocks() {
        assert_eq!(body("［＃３字下げ］詩"), "<p style=\"margin-inline-start:3em;\">詩</p>");
        assert_eq!(body("本文［＃地付き］署名"), "<p>本文</p><p style=\"text-align:end;\">署名</p>");
        assert_eq!(body("［＃地から２字上げ］日付"), "<p style=\"text-align:end;margin-inline-end:2em;\">日付</p>");
        assert_eq!(
            body("［＃ここから２字下げ、折り返して３字下げ］\n一行\n［＃ここで字下げ終わり］"),
            "<div class=\"ind\" style=\"margin-inline-start:3em;text-indent:-1em\"><p>一行</p></div>"
        );
        assert_eq!(body("前\n［＃改ページ］\n後"), "<p>前</p><div class=\"pagebreak\"></div><p>後</p>");
        assert_eq!(body("一\n\n二"), "<p>一</p><p><br></p><p>二</p>");
        // 閉じ忘れたブロックは最後に閉じる
        assert_eq!(body("［＃ここから１字下げ］\nあ"), "<div class=\"ind\" style=\"margin-inline-start:1em;text-indent:0em\"><p>あ</p></div>");
    }
}
