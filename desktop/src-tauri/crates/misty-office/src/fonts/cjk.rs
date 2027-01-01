use std::collections::{HashMap, HashSet};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU8, Ordering};

use skrifa::{FontRef, MetadataProvider};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Region {
    Jp,
    Sc,
    Tc,
    Kr,
}

impl Region {
    pub const ALL: [Region; 4] = [Region::Jp, Region::Sc, Region::Tc, Region::Kr];

    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Jp => "jp",
            Self::Sc => "sc",
            Self::Tc => "tc",
            Self::Kr => "kr",
        }
    }

    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        let c = code.trim().to_ascii_lowercase();
        Some(match c.as_str() {
            "jp" | "ja" | "jpn" => Self::Jp,
            "sc" | "zh" | "zh-cn" | "zh-sg" | "zh-hans" | "zh-hans-cn" => Self::Sc,
            "tc" | "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant" | "zh-hant-tw" | "zh-hant-hk" => {
                Self::Tc
            }
            "kr" | "ko" | "ko-kr" | "kor" => Self::Kr,
            _ if c.starts_with("ja") => Self::Jp,
            _ if c.starts_with("ko") => Self::Kr,
            _ if c.starts_with("zh-hant") || c.starts_with("zh-tw") || c.starts_with("zh-hk") => {
                Self::Tc
            }
            _ if c.starts_with("zh") => Self::Sc,
            _ => return None,
        })
    }

    fn index(self) -> u8 {
        match self {
            Self::Jp => 0,
            Self::Sc => 1,
            Self::Tc => 2,
            Self::Kr => 3,
        }
    }

    fn from_index(i: u8) -> Self {
        match i {
            1 => Self::Sc,
            2 => Self::Tc,
            3 => Self::Kr,
            _ => Self::Jp,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Style {
    Sans,
    Serif,
}

impl Style {
    fn code(self) -> &'static str {
        match self {
            Self::Sans => "sans",
            Self::Serif => "serif",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Variant {
    pub region: Region,
    pub style: Style,
    pub weight: u16,
}

impl Variant {
    #[must_use]
    pub fn new(region: Region, style: Style, bold: bool) -> Self {
        let weight = if bold && style == Style::Sans {
            700
        } else {
            400
        };
        Self {
            region,
            style,
            weight,
        }
    }

    #[must_use]
    pub fn key(self) -> String {
        format!(
            "{}-{}-{}",
            self.region.code(),
            self.style.code(),
            self.weight
        )
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        let mut parts = key.split('-');
        let region = Region::parse(parts.next()?)?;
        let style = match parts.next()? {
            "sans" => Style::Sans,
            "serif" => Style::Serif,
            _ => return None,
        };
        let weight = match parts.next()? {
            "400" => 400,
            "700" if style == Style::Sans => 700,
            _ => return None,
        };
        parts.next().is_none().then_some(Self {
            region,
            style,
            weight,
        })
    }

    #[must_use]
    pub fn in_region(self, region: Region) -> Self {
        Self { region, ..self }
    }

    #[must_use]
    pub fn chain(self) -> [Variant; 4] {
        let mut out = [self; 4];
        let mut i = 1;
        for r in Region::ALL {
            if r != self.region {
                out[i] = self.in_region(r);
                i += 1;
            }
        }
        out
    }
}

#[must_use]
pub fn css_family(region: Region, style: Style) -> String {
    let r = match region {
        Region::Jp => "JP",
        Region::Sc => "SC",
        Region::Tc => "TC",
        Region::Kr => "KR",
    };
    let s = match style {
        Style::Sans => "Sans",
        Style::Serif => "Serif",
    };
    format!("Misty CJK {r} {s}")
}

fn fold(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut space = false;
    for ch in name.trim().chars() {
        let ch = match u32::from(ch) {
            0xFF01..=0xFF5E => char::from_u32(u32::from(ch) - 0xFEE0).unwrap_or(ch),
            0x3000 => ' ',
            _ => ch,
        };
        if ch == ' ' {
            if !space && !out.is_empty() {
                out.push(' ');
            }
            space = true;
            continue;
        }
        space = false;
        out.push(ch.to_ascii_lowercase());
    }
    out.trim_end().to_owned()
}

#[must_use]
pub fn east_asian(name: &str) -> Option<(Region, Style)> {
    use Region::{Jp, Kr, Sc, Tc};
    use Style::{Sans, Serif};
    let key = fold(name);
    let base = [
        "light", "medium", "regular", "bold", "semibold", "demibold", "ui",
    ]
    .iter()
    .fold(key.as_str(), |k, suffix| {
        k.strip_suffix(suffix).map_or(k, str::trim_end)
    })
    .to_owned();
    let hit = |k: &str| -> Option<(Region, Style)> {
        Some(match k {
            "ms gothic"
            | "ms pgothic"
            | "ms ui gothic"
            | "msゴシック"
            | "ms ゴシック"
            | "ms pゴシック"
            | "meiryo"
            | "メイリオ"
            | "yu gothic"
            | "游ゴシック"
            | "游ゴシック体"
            | "yugothic"
            | "biz udgothic"
            | "biz udpgothic"
            | "biz udゴシック"
            | "biz udpゴシック"
            | "hiragino sans"
            | "hiragino kaku gothic pro"
            | "hiragino kaku gothic pron"
            | "ヒラギノ角ゴ pro"
            | "ヒラギノ角ゴ pron"
            | "ヒラギノ角ゴシック"
            | "osaka"
            | "noto sans jp"
            | "noto sans cjk jp"
            | "source han sans jp"
            | "source han sans"
            | "ipagothic"
            | "ipaexgothic"
            | "ipaゴシック"
            | "ipaexゴシック"
            | "takaogothic" => (Jp, Sans),
            "ms mincho"
            | "ms pmincho"
            | "ms 明朝"
            | "ms p明朝"
            | "ms明朝"
            | "yu mincho"
            | "游明朝"
            | "游明朝体"
            | "yumincho"
            | "biz udmincho"
            | "biz udpmincho"
            | "biz ud明朝"
            | "biz udp明朝"
            | "hiragino mincho pro"
            | "hiragino mincho pron"
            | "ヒラギノ明朝 pro"
            | "ヒラギノ明朝 pron"
            | "noto serif jp"
            | "noto serif cjk jp"
            | "source han serif jp"
            | "source han serif"
            | "ipamincho"
            | "ipaexmincho"
            | "ipa明朝"
            | "ipaex明朝" => (Jp, Serif),
            "microsoft yahei"
            | "微软雅黑"
            | "dengxian"
            | "等线"
            | "simhei"
            | "黑体"
            | "pingfang sc"
            | "苹方-简"
            | "heiti sc"
            | "stheiti"
            | "华文黑体"
            | "noto sans sc"
            | "noto sans cjk sc"
            | "source han sans sc"
            | "source han sans cn"
            | "思源黑体"
            | "wenquanyi micro hei"
            | "文泉驿微米黑" => (Sc, Sans),
            "simsun"
            | "宋体"
            | "nsimsun"
            | "新宋体"
            | "simsun-extb"
            | "fangsong"
            | "仿宋"
            | "kaiti"
            | "楷体"
            | "stsong"
            | "华文宋体"
            | "stkaiti"
            | "华文楷体"
            | "stfangsong"
            | "华文仿宋"
            | "songti sc"
            | "宋体-简"
            | "noto serif sc"
            | "noto serif cjk sc"
            | "source han serif sc"
            | "source han serif cn"
            | "思源宋体" => (Sc, Serif),
            "microsoft jhenghei" | "微軟正黑體" | "pingfang tc" | "pingfang hk" | "蘋方-繁"
            | "heiti tc" | "黑體-繁" | "noto sans tc" | "noto sans hk" | "noto sans cjk tc"
            | "source han sans tc" | "source han sans tw" | "思源黑體" => (Tc, Sans),
            "pmingliu"
            | "新細明體"
            | "mingliu"
            | "細明體"
            | "mingliu_hkscs"
            | "細明體_hkscs"
            | "pmingliu-extb"
            | "mingliu-extb"
            | "dfkai-sb"
            | "標楷體"
            | "songti tc"
            | "宋體-繁"
            | "lisong pro"
            | "儷宋 pro"
            | "noto serif tc"
            | "noto serif cjk tc"
            | "source han serif tc"
            | "source han serif tw"
            | "思源宋體" => (Tc, Serif),
            "malgun gothic"
            | "맑은 고딕"
            | "gulim"
            | "굴림"
            | "gulimche"
            | "굴림체"
            | "dotum"
            | "돋움"
            | "dotumche"
            | "돋움체"
            | "apple sd gothic neo"
            | "애플 sd 산돌고딕 neo"
            | "nanum gothic"
            | "나눔고딕"
            | "nanumgothic"
            | "noto sans kr"
            | "noto sans cjk kr"
            | "source han sans kr"
            | "source han sans k"
            | "본고딕" => (Kr, Sans),
            "batang"
            | "바탕"
            | "batangche"
            | "바탕체"
            | "gungsuh"
            | "궁서"
            | "gungsuhche"
            | "궁서체"
            | "applemyungjo"
            | "nanum myeongjo"
            | "나눔명조"
            | "nanummyeongjo"
            | "noto serif kr"
            | "noto serif cjk kr"
            | "source han serif kr"
            | "source han serif k"
            | "본명조" => (Kr, Serif),
            _ => return None,
        })
    };
    hit(&key).or_else(|| hit(&base))
}

#[must_use]
pub fn is_cjk(ch: char) -> bool {
    matches!(u32::from(ch),
        0x1100..=0x11FF
        | 0x2E80..=0x2FDF
        | 0x2FF0..=0x2FFF
        | 0x3000..=0x303F
        | 0x3040..=0x30FF
        | 0x3100..=0x312F
        | 0x3130..=0x318F
        | 0x3190..=0x31FF
        | 0x3200..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA960..=0xA97F
        | 0xAC00..=0xD7AF
        | 0xD7B0..=0xD7FF
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE1F
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFFEF
        | 0x1F200..=0x1F2FF
        | 0x20000..=0x3134F
    )
}

#[must_use]
pub fn nominal_advance_em(ch: char, style: Style) -> Option<f32> {
    let hangul = match style {
        Style::Sans => 0.92,
        Style::Serif => 0.966,
    };
    match u32::from(ch) {
        0xFF61..=0xFF9D | 0xFFE8..=0xFFEE => Some(0.5),
        0x3131..=0x318E | 0xAC00..=0xD7A3 | 0xFFA0..=0xFFDC => Some(hangul),
        0x3041..=0x3096
        | 0x309B..=0x30FF
        | 0x3105..=0x312F
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF01..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x3134F => Some(1.0),
        _ => None,
    }
}

fn script_region(ch: char) -> Option<Region> {
    match u32::from(ch) {
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => Some(Region::Jp),
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFFA0..=0xFFDC => {
            Some(Region::Kr)
        }
        0x3100..=0x312F | 0x31A0..=0x31BF => Some(Region::Tc),
        _ => None,
    }
}

static DEFAULT_REGION: AtomicU8 = AtomicU8::new(0);

#[must_use]
pub fn default_region() -> Region {
    Region::from_index(DEFAULT_REGION.load(Ordering::Relaxed))
}

pub fn set_default_region(region: Region) {
    DEFAULT_REGION.store(region.index(), Ordering::Relaxed);
}

#[must_use]
pub fn region_for(family: Option<&str>, text: &str) -> Region {
    if let Some((region, _)) = family.and_then(east_asian) {
        return region;
    }
    text.chars()
        .take(4096)
        .find_map(script_region)
        .unwrap_or_else(default_region)
}

pub const MAX_SLICE_BYTES: usize = 16 << 20;
pub const MAX_TOTAL_SLICE_BYTES: usize = 512 << 20;
pub const MAX_SLICES: usize = 8192;

#[derive(Default)]
struct Registry {
    faces: Vec<&'static [u8]>,
    total: usize,
    index: HashMap<(Variant, char), u32>,
    seen: HashSet<(Variant, u64)>,
}

static REGISTRY: RwLock<Option<Registry>> = RwLock::new(None);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SliceError {
    UnknownVariant,
    Unreadable(String),
    Limit,
}

impl std::fmt::Display for SliceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownVariant => f.write_str("unknown CJK font variant"),
            Self::Unreadable(why) => write!(f, "unreadable font slice: {why}"),
            Self::Limit => f.write_str("font slice limit reached"),
        }
    }
}

impl std::error::Error for SliceError {}

fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn register_slice(variant: Variant, bytes: &[u8]) -> Result<usize, SliceError> {
    let sfnt = if crate::fonts::woff2::is_woff2(bytes) {
        crate::fonts::woff2::to_sfnt(bytes, MAX_SLICE_BYTES)
            .map_err(|e| SliceError::Unreadable(e.to_string()))?
    } else {
        if bytes.len() > MAX_SLICE_BYTES {
            return Err(SliceError::Limit);
        }
        bytes.to_vec()
    };
    let font = FontRef::new(&sfnt).map_err(|e| SliceError::Unreadable(e.to_string()))?;
    let chars: Vec<char> = font
        .charmap()
        .mappings()
        .filter_map(|(cp, _)| char::from_u32(cp))
        .collect();
    let print = fingerprint(&sfnt);
    let mut guard = REGISTRY
        .write()
        .map_err(|_| SliceError::Unreadable("registry poisoned".into()))?;
    let reg = guard.get_or_insert_with(Registry::default);
    if reg.seen.contains(&(variant, print)) {
        return Ok(chars.len());
    }
    if reg.faces.len() >= MAX_SLICES || reg.total + sfnt.len() > MAX_TOTAL_SLICE_BYTES {
        return Err(SliceError::Limit);
    }
    reg.total += sfnt.len();
    let leaked: &'static [u8] = Box::leak(sfnt.into_boxed_slice());
    let at = u32::try_from(reg.faces.len()).map_err(|_| SliceError::Limit)?;
    reg.faces.push(leaked);
    reg.seen.insert((variant, print));
    for ch in &chars {
        reg.index.entry((variant, *ch)).or_insert(at);
    }
    Ok(chars.len())
}

#[must_use]
pub fn loaded_face(variant: Variant, ch: char) -> Option<&'static [u8]> {
    let guard = REGISTRY.read().ok()?;
    let reg = guard.as_ref()?;
    let at = *reg.index.get(&(variant, ch))?;
    reg.faces.get(at as usize).copied()
}

#[must_use]
pub fn any_loaded(ch: char) -> Option<&'static [u8]> {
    let region = default_region();
    for style in [Style::Sans, Style::Serif] {
        for weight in [false, true] {
            for v in Variant::new(region, style, weight).chain() {
                if let Some(face) = loaded_face(v, ch) {
                    return Some(face);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_and_full_width_names_fold_to_the_same_font() {
        assert_eq!(
            east_asian("ＭＳ Ｐゴシック"),
            Some((Region::Jp, Style::Sans))
        );
        assert_eq!(east_asian("MS PGothic"), Some((Region::Jp, Style::Sans)));
        assert_eq!(east_asian("ＭＳ 明朝"), Some((Region::Jp, Style::Serif)));
        assert_eq!(
            east_asian("Yu Gothic Medium"),
            Some((Region::Jp, Style::Sans))
        );
        assert_eq!(
            east_asian("游ゴシック Light"),
            Some((Region::Jp, Style::Sans))
        );
        assert_eq!(east_asian("等线"), Some((Region::Sc, Style::Sans)));
        assert_eq!(east_asian("宋体"), Some((Region::Sc, Style::Serif)));
        assert_eq!(east_asian("新細明體"), Some((Region::Tc, Style::Serif)));
        assert_eq!(east_asian("微軟正黑體"), Some((Region::Tc, Style::Sans)));
        assert_eq!(east_asian("맑은 고딕"), Some((Region::Kr, Style::Sans)));
        assert_eq!(east_asian("바탕"), Some((Region::Kr, Style::Serif)));
        assert_eq!(east_asian("Calibri"), None);
        assert_eq!(east_asian("Gothic"), None, "no substring guessing");
    }

    #[test]
    fn variant_keys_round_trip_and_serif_has_no_bold() {
        for key in ["jp-sans-400", "jp-sans-700", "kr-serif-400", "tc-sans-700"] {
            assert_eq!(Variant::from_key(key).unwrap().key(), key);
        }
        assert_eq!(Variant::from_key("jp-serif-700"), None);
        assert_eq!(Variant::new(Region::Sc, Style::Serif, true).weight, 400);
        assert_eq!(
            Variant::new(Region::Tc, Style::Sans, false)
                .chain()
                .map(|v| v.region),
            [Region::Tc, Region::Jp, Region::Sc, Region::Kr]
        );
    }

    #[test]
    fn a_latin_cell_takes_its_region_from_kana_or_hangul() {
        assert_eq!(region_for(Some("Calibri"), "東京と大阪"), Region::Jp);
        assert_eq!(region_for(Some("Calibri"), "서울 漢字"), Region::Kr);
        assert_eq!(
            region_for(Some("宋体"), "ひらがな"),
            Region::Sc,
            "the font wins"
        );
        assert_eq!(region_for(None, "中文"), default_region());
    }
}
