# Bundled fonts

Embedded by `misty-fonts` (Sheets and Slides) and `misty-docs-layout` (Docs), and
credited in the repository's `NOTICE`. No system font is searched, so layout is the
same on every machine.

| File | Family | License | Source |
| --- | --- | --- | --- |
| `Roboto-Regular.ttf` | Roboto | Apache-2.0 | [github.com/googlefonts/roboto-2](https://github.com/googlefonts/roboto-2) |
| `Roboto-Bold.ttf` | Roboto Bold | Apache-2.0 | same |
| `Roboto-Italic.ttf` | Roboto Italic | Apache-2.0 | same |
| `Roboto-BoldItalic.ttf` | Roboto Bold Italic | Apache-2.0 | same |
| `Caladea-Regular.ttf` | Caladea | Apache-2.0 | [github.com/huertatipografica/Caladea](https://github.com/huertatipografica/Caladea) (Huerta Tipografía; croscore) |
| `Caladea-Bold.ttf` | Caladea Bold | Apache-2.0 | same |
| `Caladea-Italic.ttf` | Caladea Italic | Apache-2.0 | same |
| `Caladea-BoldItalic.ttf` | Caladea Bold Italic | Apache-2.0 | same |
| `Carlito-Regular.ttf` | Carlito | SIL OFL-1.1 | [github.com/googlefonts/carlito](https://github.com/googlefonts/carlito) (The Carlito Project Authors; croscore) |
| `Carlito-Bold.ttf` | Carlito Bold | SIL OFL-1.1 | same |
| `Carlito-Italic.ttf` | Carlito Italic | SIL OFL-1.1 | same |
| `Carlito-BoldItalic.ttf` | Carlito Bold Italic | SIL OFL-1.1 | same |
| `liberation/LiberationSans-Regular.ttf` | Liberation Sans | SIL OFL-1.1 | [github.com/liberationfonts/liberation-fonts](https://github.com/liberationfonts/liberation-fonts) (Red Hat / Google; `liberation-fonts-ttf-2.1.5`) |
| `liberation/LiberationSans-Bold.ttf` | Liberation Sans Bold | SIL OFL-1.1 | same |
| `liberation/LiberationSans-Italic.ttf` | Liberation Sans Italic | SIL OFL-1.1 | same |
| `liberation/LiberationSans-BoldItalic.ttf` | Liberation Sans Bold Italic | SIL OFL-1.1 | same |
| `liberation/LiberationSerif-Regular.ttf` | Liberation Serif | SIL OFL-1.1 | same |
| `liberation/LiberationSerif-Bold.ttf` | Liberation Serif Bold | SIL OFL-1.1 | same |
| `liberation/LiberationSerif-Italic.ttf` | Liberation Serif Italic | SIL OFL-1.1 | same |
| `liberation/LiberationSerif-BoldItalic.ttf` | Liberation Serif Bold Italic | SIL OFL-1.1 | same |
| `liberation/LiberationMono-Regular.ttf` | Liberation Mono | SIL OFL-1.1 | same |
| `liberation/LiberationMono-Bold.ttf` | Liberation Mono Bold | SIL OFL-1.1 | same |
| `liberation/LiberationMono-Italic.ttf` | Liberation Mono Italic | SIL OFL-1.1 | same |
| `liberation/LiberationMono-BoldItalic.ttf` | Liberation Mono Bold Italic | SIL OFL-1.1 | same |
| `NotoEmoji-Variable.ttf` | Noto Emoji | SIL OFL-1.1 | [github.com/google/fonts](https://github.com/google/fonts) (`ofl/notoemoji/NotoEmoji[wght].ttf`) |
| `NotoSansSymbols2-Subset.ttf` | Noto Sans Symbols 2 (subset) | SIL OFL-1.1 | [github.com/google/fonts](https://github.com/google/fonts) (`ofl/notosanssymbols2/NotoSansSymbols2-Regular.ttf`, version 2.008) |

| File | Release | SHA-256 |
| --- | --- | --- |
| `noto/NotoSansArabic-Regular.ttf` | `NotoSansArabic-v2.013`, https://github.com/notofonts/arabic/releases/download/NotoSansArabic-v2.013/NotoSansArabic-v2.013.zip (zip SHA-256 `1301aceaea84c501cf2e6dcfb3182e2328c8eae5725817fcb239672bda7154f1`), `NotoSansArabic/unhinted/ttf/` | `bd86ca02f087d7f3c3788ba458fb6b73744c7639ed276b8d870dba6def6c40d0` |
| `noto/NotoSansArabic-Bold.ttf` | same | `f4cb79f842a07d1bcf597879574358fb7010f73761396d1d0f2445dfedb4d2ca` |
| `noto/NotoNaskhArabic-Regular.ttf` | `NotoNaskhArabic-v2.021`, https://github.com/notofonts/arabic/releases/download/NotoNaskhArabic-v2.021/NotoNaskhArabic-v2.021.zip (zip SHA-256 `6c050ab9bd087d69b733c505a7576e60c528c2f33cd7b91005a5bd7da4514032`), `NotoNaskhArabic/unhinted/ttf/` | `c34fdbd98af4dbc45ca192a23d2eeb77032add83086f5fe32957d23b3f36b221` |
| `noto/NotoNaskhArabic-Bold.ttf` | same | `380ac34b249d336e1a43c21053df440594e1e3db8f75fabd4d85b649ca1ea4c6` |

Roboto and Caladea are licensed under the Apache License 2.0 — the same license
as this repository. Each carries the Apache-2.0 license string in its `name`
table (verified on import).

Carlito, the **Liberation** families and **Noto Emoji** are licensed under the
**SIL Open Font License 1.1** (each carries the OFL license record and URL, `name` ID 13/14,
`scripts.sil.org/OFL` — verified on import). The OFL is a permissive license that
governs only the font file, not this Apache-2.0 code, and carries **no** copyleft
or relicensing effect. The fonts are embedded as `include_bytes!` asset bytes,
not pulled in as a crate dependency, so `cargo-deny` does not scan them (no
`deny.toml` allowlist change is required). The OFL obligations are met by shipping
each license text unmodified alongside the fonts in
[`LICENSES/OFL-1.1-Carlito.txt`](LICENSES/OFL-1.1-Carlito.txt) and
[`LICENSES/OFL-1.1-Liberation.txt`](LICENSES/OFL-1.1-Liberation.txt) and
[`LICENSES/OFL-1.1-NotoEmoji.txt`](LICENSES/OFL-1.1-NotoEmoji.txt); we
redistribute the fonts unmodified and do not sell them standalone or reuse a
reserved font name for a modified font. (Noto Emoji's OFL declares no Reserved
Font Name, and the file is redistributed byte-for-byte as upstream publishes it
— only the filename is spelled without the variable-axis brackets, which the
licence does not govern.)

Provenance: the Carlito TTFs and `OFL.txt` were downloaded from
`googlefonts/carlito` (`main`, commit
`3a810cab78ebd6e2e4eed42af9e8453c4f9b850a`) under `fonts/ttf/`. The Liberation
TTFs and `LICENSE` were extracted from the official
`liberation-fonts-ttf-2.1.5.tar.gz` release tarball
(`github.com/liberationfonts/liberation-fonts`); each `.ttf` was verified as a
valid TrueType (sfnt version `0x00010000`) before committing.

The Arabic faces are unmodified, unhinted files from Google's releases; their licence is
[`LICENSES/OFL-1.1-NotoArabic.txt`](LICENSES/OFL-1.1-NotoArabic.txt).

## Roles

- **Roboto** is the default family and the ultimate fallback.
- **Caladea** stands in for Cambria, **Carlito** for Calibri, and **Liberation Sans,
  Serif and Mono** for Arial/Helvetica, Times New Roman and Courier New. Each has the
  same letter widths as the font it replaces, so line and page breaks are preserved.
- **Noto Sans Arabic** and **Noto Naskh Arabic** are fallbacks only (Sheets and Slides):
  Naskh when the run's family is a serif one, else Sans. Italic draws upright.
- **Noto Sans Symbols 2** is the **symbol base**: a subset
  of the upstream face to arrows (U+2190–21FF), miscellaneous technical
  (U+2300–23FF), geometric shapes (U+25A0–25FF), miscellaneous symbols
  (U+2600–26FF), dingbats (U+2700–27BF) and miscellaneous symbols and arrows
  (U+2B00–2BFF): 631 code points, 151 KB (82 KB brotli) against 1.2 MB whole.
  It is after Noto Emoji in the chain, so it only draws what nothing else does —
  the ballot boxes and check marks of forms (☐ ☒ ✓ ✕) above all. Made with
  `python3 -m fontTools.subset NotoSansSymbols2-Regular.ttf
  --unicodes="U+2190-21FF,U+2300-23FF,U+25A0-25FF,U+2600-26FF,U+2700-27BF,U+2B00-2BFF"
  --layout-features='*' --name-IDs='*' --name-legacy --name-languages='*'
  --notdef-outline`. The OFL permits a modified version; the upstream licence
  declares no Reserved Font Name, so the family name is kept, and the licence
  text ships unmodified as `LICENSES/OFL-1.1-NotoSansSymbols2.txt`.
- **Noto Emoji** is the **monochrome emoji base**, last in
  the fallback chain so a pictographic face can never win a code point a text
  face covers. Emoji carry no bold or italic, so all four ids address the same
  bytes and the shaper registers the blob once.

  It is deliberately the monochrome face, not a colour one. Colour emoji are
  large: Noto Color Emoji is 10.87 MB as CBDT bitmaps (9.24 MB brotli) and
  4.99 MB as COLRv1 (2.47 MB brotli), against 1.89 MB (1.12 MB brotli) for this
  outline face. So the base guarantees an emoji always draws *as itself* —
  offline, headless, on a machine with no emoji font, and before any network
  face arrives — and a host upgrades it to colour through
  `ParleyShaper::register_fallback_font`, the same seam the browser already uses
  for CJK. A face carrying colour glyphs is placed at the FRONT of the fallback
  chain, so the upgrade actually takes effect.

  A code point the base covers is still reported through
  `FontRegistry::missing_coverage`, because a monochrome stand-in for a colour
  emoji is a downgrade a host must be able to learn about and repair; without
  that, bundling the base would have silently switched the browser's colour
  fetch off.
