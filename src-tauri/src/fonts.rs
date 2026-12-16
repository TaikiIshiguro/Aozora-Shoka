//! 端末に入っている日本語フォントの一覧（DirectWrite で列挙）。

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontInfo {
    /// 表示名（日本語名があれば日本語）
    pub name: String,
    /// CSS の font-family に使う名前（英語名）
    pub family: String,
}

#[cfg(windows)]
pub fn japanese_fonts() -> Result<Vec<FontInfo>, String> {
    use windows::core::BOOL;
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::core::{PCWSTR, w};

    unsafe fn name_of(names: &IDWriteLocalizedStrings, locale: PCWSTR) -> Option<String> {
        let mut idx = 0u32;
        let mut exists = BOOL(0);
        unsafe { names.FindLocaleName(locale, &mut idx, &mut exists) }.ok()?;
        if !exists.as_bool() {
            return None;
        }
        let len = unsafe { names.GetStringLength(idx) }.ok()?;
        let mut buf = vec![0u16; len as usize + 1];
        unsafe { names.GetString(idx, &mut buf) }.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    let mut out = Vec::new();
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(|e| e.to_string())?;
        let mut coll: Option<IDWriteFontCollection> = None;
        factory.GetSystemFontCollection(&mut coll, false).map_err(|e| e.to_string())?;
        let coll = coll.ok_or("フォント一覧を取得できません")?;
        for i in 0..coll.GetFontFamilyCount() {
            let Ok(fam) = coll.GetFontFamily(i) else { continue };
            let Ok(font) = fam.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL) else {
                continue;
            };
            if font.IsSymbolFont().as_bool() {
                continue;
            }
            // ひらがな・カタカナ・漢字を持つものを日本語フォントとみなす
            let has = |c: char| font.HasCharacter(c as u32).map(|b| b.as_bool()).unwrap_or(false);
            if !(has('あ') && has('ア') && has('漢') && has('永')) {
                continue;
            }
            let Ok(names) = fam.GetFamilyNames() else { continue };
            let en = name_of(&names, w!("en-us")).or_else(|| name_of(&names, w!("en")));
            let ja = name_of(&names, w!("ja-jp")).or_else(|| name_of(&names, w!("ja")));
            let Some(family) = en.clone().or_else(|| ja.clone()) else { continue };
            out.push(FontInfo { name: ja.unwrap_or_else(|| family.clone()), family });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.family == b.family);
    Ok(out)
}

#[cfg(not(windows))]
pub fn japanese_fonts() -> Result<Vec<FontInfo>, String> {
    Ok(Vec::new())
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn lists_japanese_fonts() {
        let fonts = super::japanese_fonts().unwrap();
        // Windows 標準の日本語フォントが含まれる
        assert!(fonts.iter().any(|f| f.family == "Yu Mincho" || f.family == "MS Mincho"), "{fonts:?}");
        assert!(fonts.iter().all(|f| !f.family.starts_with('@')));
    }
}
