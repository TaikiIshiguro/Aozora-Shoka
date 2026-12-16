//! 外字（JIS X 0213 の面区点・Unicode 指定）を文字に変換する。

use regex_lite::Regex;
use std::sync::LazyLock;

static TABLE: &[u8] = include_bytes!("jisx0213.bin");
const CELLS: usize = 2 * 94 * 94;

fn u32_at(i: usize) -> u32 {
    let b = &TABLE[i * 4..i * 4 + 4];
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// 面区点 → 文字列（合成列は2文字）
pub fn from_men_ku_ten(men: u32, ku: u32, ten: u32) -> Option<String> {
    if !(1..=2).contains(&men) || !(1..=94).contains(&ku) || !(1..=94).contains(&ten) {
        return None;
    }
    let idx = ((men - 1) * 94 * 94 + (ku - 1) * 94 + (ten - 1)) as usize;
    let v = u32_at(idx);
    if v == 0 {
        return None;
    }
    if v & 0x8000_0000 != 0 {
        let p = CELLS + ((v & 0x7fff_ffff) as usize) * 2;
        let a = char::from_u32(u32_at(p))?;
        let b = char::from_u32(u32_at(p + 1))?;
        return Some([a, b].iter().collect());
    }
    char::from_u32(v).map(String::from)
}

static MKT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([12])-(\d{1,2})-(\d{1,2})").unwrap());
static UPLUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"U\+([0-9A-Fa-f]{4,6})").unwrap());

/// 「第3水準1-85-25」「U+5F45」などを含む説明文から文字を得る
pub fn from_description(desc: &str) -> Option<String> {
    let desc = super::to_ascii_digits(desc);
    if let Some(c) = UPLUS.captures(&desc) {
        if let Some(ch) = u32::from_str_radix(&c[1], 16).ok().and_then(char::from_u32) {
            return Some(ch.to_string());
        }
    }
    let c = MKT.captures(&desc)?;
    from_men_ku_ten(c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup() {
        assert_eq!(from_men_ku_ten(2, 12, 93).as_deref(), Some("扭"));
        assert_eq!(from_men_ku_ten(1, 1, 1).as_deref(), Some("\u{3000}"));
        assert_eq!(from_description("「てへん＋丑」、第4水準2-12-93").as_deref(), Some("扭"));
        assert_eq!(from_description("「口＋世」、U+546D、123-4").as_deref(), Some("呭"));
        assert_eq!(from_description("「かきくけこ」"), None);
        // 合成列（か゚）
        assert_eq!(from_men_ku_ten(1, 4, 87).map(|s| s.chars().count()), Some(2));
    }
}
