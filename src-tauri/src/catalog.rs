//! 青空文庫の作品リスト（list_person_all_extended_utf8.csv）の読み込みと検索。
//! CSV は「作品×人物」の行なので、作品IDでまとめる。

use serde::Serialize;
use std::collections::HashMap;

pub const CSV_NAME: &str = "list_person_all_extended_utf8.csv";
pub const LIST_URL: &str = "https://www.aozora.gr.jp/index_pages/list_person_all_extended_utf8.zip";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    pub name: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub id: String,
    pub title: String,
    pub title_yomi: String,
    pub subtitle: String,
    pub kana: String,
    pub ndc: String,
    pub copyright: bool,
    pub card_url: String,
    pub text_url: String,
    pub html_url: String,
    pub persons: Vec<Person>,
    #[serde(skip)]
    sort: String,
    #[serde(skip)]
    key_title: String,
    #[serde(skip)]
    key_all: String,
}

impl Work {
    /// 題名・読み・著者名・著者の読みを正規化した検索用の文字列
    pub fn search_key(&self) -> &str {
        &self.key_all
    }

    pub fn authors(&self) -> String {
        let names: Vec<&str> = self.persons.iter().filter(|p| p.role == "著者").map(|p| p.name.as_str()).collect();
        if names.is_empty() {
            self.persons.first().map(|p| p.name.clone()).unwrap_or_default()
        } else {
            names.join("、")
        }
    }
}

pub struct Catalog {
    pub works: Vec<Work>,
    by_id: HashMap<String, usize>,
    /// 作品リストファイルの更新日時（UNIX ミリ秒）
    pub updated: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub total: usize,
    pub works: Vec<Work>,
}

/// 検索用の正規化: 全角英数→半角、小文字化、カタカナ→ひらがな、空白・中黒を除く
pub fn normalize(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        };
        if c.is_whitespace() || c == '・' || c == '･' {
            continue;
        }
        o.extend(c.to_lowercase());
    }
    o
}

impl Catalog {
    pub fn from_csv(bytes: &[u8], updated: u64) -> Result<Catalog, String> {
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let mut rdr = csv::ReaderBuilder::new().has_headers(true).flexible(true).from_reader(bytes);
        let headers = rdr.headers().map_err(|e| e.to_string())?.clone();
        let col = |name: &str| headers.iter().position(|h| h == name).ok_or(format!("列がありません: {name}"));
        let c_id = col("作品ID")?;
        let c_title = col("作品名")?;
        let c_yomi = col("作品名読み")?;
        let c_sort = col("ソート用読み")?;
        let c_sub = col("副題")?;
        let c_kana = col("文字遣い種別")?;
        let c_ndc = col("分類番号")?;
        let c_copy = col("作品著作権フラグ")?;
        let c_card = col("図書カードURL")?;
        let c_pid = col("人物ID")?;
        let c_sei = col("姓")?;
        let c_mei = col("名")?;
        let c_sei_y = col("姓読み")?;
        let c_mei_y = col("名読み")?;
        let c_role = col("役割フラグ")?;
        let c_txt = col("テキストファイルURL")?;
        let c_html = col("XHTML/HTMLファイルURL")?;

        let mut works: Vec<Work> = Vec::new();
        let mut by_id: HashMap<String, usize> = HashMap::new();
        let mut person_yomi: Vec<String> = Vec::new();
        for rec in rdr.records() {
            let r = rec.map_err(|e| e.to_string())?;
            let g = |i: usize| r.get(i).unwrap_or("").to_string();
            let name = format!("{}{}", g(c_sei), g(c_mei));
            let yomi = format!("{}{}", g(c_sei_y), g(c_mei_y));
            let person = Person { id: g(c_pid), name, role: g(c_role) };
            let id = g(c_id);
            match by_id.get(&id) {
                Some(&i) => {
                    person_yomi[i].push_str(&yomi);
                    works[i].persons.push(person);
                }
                None => {
                    by_id.insert(id.clone(), works.len());
                    person_yomi.push(yomi);
                    works.push(Work {
                        id,
                        title: g(c_title),
                        title_yomi: g(c_yomi),
                        subtitle: g(c_sub),
                        kana: g(c_kana),
                        ndc: g(c_ndc),
                        copyright: g(c_copy) == "あり",
                        card_url: g(c_card),
                        text_url: g(c_txt),
                        html_url: g(c_html),
                        persons: vec![person],
                        sort: g(c_sort),
                        key_title: String::new(),
                        key_all: String::new(),
                    });
                }
            }
        }
        for (w, py) in works.iter_mut().zip(&person_yomi) {
            w.key_title = normalize(&format!("{}{}", w.title, w.title_yomi));
            let persons: String = w.persons.iter().map(|p| p.name.as_str()).collect();
            w.key_all = normalize(&format!("{}{}{}{}{}", w.title, w.title_yomi, w.subtitle, persons, py));
        }
        Ok(Catalog { works, by_id, updated })
    }

    pub fn get(&self, id: &str) -> Option<&Work> {
        self.by_id.get(id).map(|&i| &self.works[i])
    }

    pub fn search(&self, query: &str, kana: &str, person_id: &str, limit: usize) -> SearchResult {
        let tokens: Vec<String> = query.split_whitespace().map(normalize).filter(|t| !t.is_empty()).collect();
        let norm_q = normalize(query);
        let mut hits: Vec<(u8, &Work)> = self
            .works
            .iter()
            .filter(|w| kana.is_empty() || w.kana == kana)
            .filter(|w| person_id.is_empty() || w.persons.iter().any(|p| p.id == person_id))
            .filter(|w| tokens.iter().all(|t| w.key_all.contains(t.as_str())))
            .map(|w| {
                let t = normalize(&w.title);
                let score = if norm_q.is_empty() {
                    4
                } else if t == norm_q {
                    0
                } else if t.starts_with(&norm_q) {
                    1
                } else if w.key_title.contains(&norm_q) {
                    2
                } else {
                    3
                };
                (score, w)
            })
            .collect();
        if tokens.is_empty() && person_id.is_empty() {
            hits.clear();
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.sort.cmp(&b.1.sort)));
        let total = hits.len();
        SearchResult { total, works: hits.into_iter().take(limit).map(|(_, w)| w.clone()).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "\u{feff}作品ID,作品名,作品名読み,ソート用読み,副題,副題読み,原題,初出,分類番号,文字遣い種別,作品著作権フラグ,公開日,最終更新日,図書カードURL,人物ID,姓,名,姓読み,名読み,姓読みソート用,名読みソート用,姓ローマ字,名ローマ字,役割フラグ,生年月日,没年月日,人物著作権フラグ,底本名1,底本出版社名1,底本初版発行年1,入力に使用した版1,校正に使用した版1,底本の親本名1,底本の親本出版社名1,底本の親本初版発行年1,底本名2,底本出版社名2,底本初版発行年2,入力に使用した版2,校正に使用した版2,底本の親本名2,底本の親本出版社名2,底本の親本初版発行年2,入力者,校正者,テキストファイルURL,テキストファイル最終更新日,テキストファイル符号化方式,テキストファイル文字集合,テキストファイル修正回数,XHTML/HTMLファイルURL,XHTML/HTMLファイル最終更新日,XHTML/HTMLファイル符号化方式,XHTML/HTMLファイル文字集合,XHTML/HTMLファイル修正回数
\"000127\",\"羅生門\",\"らしょうもん\",\"らしようもん\",\"\",\"\",\"\",\"\",\"NDC 913\",\"新字新仮名\",\"なし\",,,\"https://www.aozora.gr.jp/cards/000879/card127.html\",\"000879\",\"芥川\",\"竜之介\",\"あくたがわ\",\"りゅうのすけ\",,,,,\"著者\",,,,,,,,,,,,,,,,,,,,\"\",\"\",\"t.zip\",,,,,\"h.html\",,,,
\"000999\",\"サンプル物語\",\"さんぷるものがたり\",\"さんふるものかたり\",\"\",\"\",\"\",\"\",\"\",\"旧字旧仮名\",\"なし\",,,\"\",\"000001\",\"作者\",\"甲\",\"さくしゃ\",\"こう\",,,,,\"著者\",,,,,,,,,,,,,,,,,,,,\"\",\"\",\"\",,,,,\"\",,,,
\"000999\",\"サンプル物語\",\"さんぷるものがたり\",\"さんふるものかたり\",\"\",\"\",\"\",\"\",\"\",\"旧字旧仮名\",\"なし\",,,\"\",\"000002\",\"訳者\",\"乙\",\"やくしゃ\",\"おつ\",,,,,\"翻訳者\",,,,,,,,,,,,,,,,,,,,\"\",\"\",\"\",,,,,\"\",,,,
";

    #[test]
    fn load_and_search() {
        let c = Catalog::from_csv(CSV.as_bytes(), 0).unwrap();
        assert_eq!(c.works.len(), 2);
        assert_eq!(c.get("000999").unwrap().persons.len(), 2);
        assert_eq!(c.get("000999").unwrap().authors(), "作者甲");
        assert_eq!(c.search("らしょうもん", "", "", 10).works[0].id, "000127");
        assert_eq!(c.search("ラショウモン", "", "", 10).total, 1);
        assert_eq!(c.search("芥川 羅生", "", "", 10).total, 1);
        assert_eq!(c.search("やくしゃ", "", "", 10).works[0].id, "000999");
        assert_eq!(c.search("", "", "000879", 10).total, 1);
        assert_eq!(c.search("羅生門", "旧字旧仮名", "", 10).total, 0);
        assert_eq!(c.search("", "", "", 10).total, 0);
    }
}
