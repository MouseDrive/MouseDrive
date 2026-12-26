# Symbol font

`symbols.ttf` holds the symbols in the interface that egui's text font lacks, such as ⚠ and ✔. It replaces the two emoji fonts of egui, which add about 0.7 MB to the program.

- **Source:** Noto Emoji 1.05, from the `epaint_default_fonts` crate that egui uses. The outlines are unchanged; the font has its own name because it is a modified version.
- **License:** SIL Open Font License 1.1, see [OFL.txt](OFL.txt). `.github/scripts/add-font-licenses.sh` adds that text to `THIRD_PARTY_LICENSES.html`, which every release contains.
- **The arrow →** is not in this file. It comes from Hack, a font that egui already builds in (see `src/ui/fonts.rs`).

## Adding a symbol

Use the character in the source. If a font lacks it, the test `every_character_in_the_source_has_a_glyph` fails. Then rebuild the font, which needs Python 3 and cargo:

```sh
python make_symbols.py
```

The script collects the characters from `src/`, so there is no list to edit. A symbol that Noto Emoji lacks needs another source font with a license that allows this.
