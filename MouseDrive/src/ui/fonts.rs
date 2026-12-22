#![deny(unsafe_code)]

use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, FontTweak};

const SYMBOLS: &str = "symbols";
/// The scale egui gives Noto Emoji, which the symbols come from.
const SYMBOL_SCALE: f32 = 0.81;
/// egui's monospace font. It has the arrow that the proportional font lacks.
const HACK: &str = "Hack";

pub fn install_fonts(ctx: &Context) {
    ctx.set_fonts(definitions());
}

fn definitions() -> FontDefinitions {
    let symbols =
        FontData::from_static(include_bytes!("../../font/symbols.ttf")).tweak(FontTweak {
            scale: SYMBOL_SCALE,
            ..Default::default()
        });
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(SYMBOLS.into(), Arc::new(symbols));
    for (family, fallbacks) in [
        (FontFamily::Proportional, &[SYMBOLS, HACK][..]),
        (FontFamily::Monospace, &[SYMBOLS][..]),
    ] {
        let names = fonts.families.entry(family).or_default();
        names.extend(fallbacks.iter().map(|name| (*name).to_owned()));
    }
    fonts
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    use eframe::egui::{FontFamily, FontId};
    use eframe::epaint::text::{Fonts, TextOptions};

    use super::*;

    /// Drawn by egui itself: shortened text, hidden passwords and negative numbers.
    const DRAWN_BY_EGUI: [char; 3] = ['…', '•', '−'];

    fn rust_files(dir: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        let (dirs, files): (Vec<_>, Vec<_>) = entries.partition(|path| path.is_dir());
        files
            .into_iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .chain(dirs.iter().flat_map(|dir| rust_files(dir)))
            .collect()
    }

    fn escaped_characters(text: &str) -> impl Iterator<Item = char> {
        text.split("\\u{")
            .skip(1)
            .filter_map(|rest| u32::from_str_radix(rest.split_once('}')?.0, 16).ok())
            .filter_map(char::from_u32)
    }

    /// Every character outside ASCII in the source, for all systems, with a file that uses it.
    fn source_characters() -> BTreeMap<char, PathBuf> {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = BTreeMap::new();
        for path in rust_files(&src) {
            let text = std::fs::read_to_string(&path).unwrap();
            for c in text.chars().chain(escaped_characters(&text)) {
                if !c.is_ascii() {
                    found.entry(c).or_insert_with(|| path.clone());
                }
            }
        }
        found
    }

    #[test]
    fn every_character_in_the_source_has_a_glyph() {
        let mut fonts = Fonts::new(TextOptions::default(), definitions());
        let characters = source_characters();
        assert!(characters.contains_key(&'→') && characters.contains_key(&'ş'));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let font = FontId::new(14.0, family);
            let missing: Vec<_> = characters
                .iter()
                .filter(|(c, _)| !fonts.has_glyph(&font, **c))
                .collect();
            assert!(missing.is_empty(), "{:?}: {missing:?}", font.family);
            assert!(DRAWN_BY_EGUI.iter().all(|c| fonts.has_glyph(&font, *c)));
        }
    }

    #[test]
    fn the_symbol_font_holds_only_what_the_source_uses() {
        let mut fonts = Fonts::new(TextOptions::default(), definitions());
        let view = &mut fonts.with_pixels_per_point(1.0);
        let characters = view.characters(&FontFamily::Proportional);
        let in_font: BTreeSet<char> = characters
            .iter()
            .filter(|(_, names)| names.iter().any(|name| name == SYMBOLS))
            .map(|(c, _)| *c)
            .collect();
        let used: BTreeSet<char> = source_characters().into_keys().collect();
        assert!(!in_font.is_empty());
        assert!(in_font.is_subset(&used), "unused: {:?}", &in_font - &used);
    }
}
