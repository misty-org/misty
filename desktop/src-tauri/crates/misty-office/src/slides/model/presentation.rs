use crate::slides::model::properties::{DocumentProperties, Lexical, token_enum, trim_xml};

pub const SLIDE_ID_MIN: u32 = 256;
pub const SLIDE_ID_MAX: u32 = 2_147_483_647;
pub const SLIDE_MASTER_ID_MIN: u32 = 2_147_483_648;
pub const SLIDE_SIZE_MIN: i32 = 914_400;
pub const SLIDE_SIZE_MAX: i32 = 51_206_400;
pub const POSITIVE_COORDINATE_MAX: i64 = 27_273_042_316_900;
pub const COORDINATE_MIN: i64 = -27_273_042_329_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Percentage(pub i32);

impl Percentage {
    pub fn to_percent_form(self) -> String {
        let sign = if self.0 < 0 { "-" } else { "" };
        let v = self.0.unsigned_abs();
        match v % 1000 {
            0 => format!("{sign}{}%", v / 1000),
            frac => {
                let text = format!("{sign}{}.{frac:03}", v / 1000);
                format!("{}%", text.trim_end_matches('0'))
            }
        }
    }
}

impl Lexical for Percentage {
    fn parse_lexical(s: &str) -> Option<Self> {
        let s = trim_xml(s);
        let Some(number) = s.strip_suffix('%') else {
            return s.parse().ok().map(Self);
        };
        let (negative, number) = match number.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, number),
        };
        let (whole, frac) = number.split_once('.').unwrap_or((number, ""));
        let all_digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty()
            || !all_digits(whole)
            || !all_digits(frac)
            || (number.contains('.') && frac.is_empty())
        {
            return None;
        }
        let mut thousandths = whole.parse::<i64>().ok()?.checked_mul(1000)?;
        for (place, b) in frac.bytes().take(3).enumerate() {
            let unit = [100, 10, 1][place];
            thousandths = thousandths.checked_add(i64::from(b - b'0') * unit)?;
        }
        let signed = if negative { -thousandths } else { thousandths };
        i32::try_from(signed).ok().map(Self)
    }
    fn to_lexical(&self) -> String {
        self.0.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Coordinate(pub i64);

impl Lexical for Coordinate {
    fn parse_lexical(s: &str) -> Option<Self> {
        let s = trim_xml(s);
        if let Ok(v) = s.parse::<i64>() {
            return Some(Self(v));
        }
        let split = s.len().checked_sub(2)?;
        let (number, unit) = (s.get(..split)?, s.get(split..)?);
        let per_unit = match unit {
            "mm" => 36_000.0,
            "cm" => 360_000.0,
            "in" => 914_400.0,
            "pt" => 12_700.0,
            "pc" | "pi" => 152_400.0,
            _ => return None,
        };
        let body = number.strip_prefix('-').unwrap_or(number);
        if body.is_empty()
            || body.starts_with('.')
            || body.ends_with('.')
            || !body.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        {
            return None;
        }
        let emu = (number.parse::<f64>().ok()? * per_unit).round();
        (emu.is_finite() && emu.abs() < 9.0e18).then_some(Self(emu as i64))
    }
    fn to_lexical(&self) -> String {
        self.0.to_string()
    }
}

token_enum!(
    ConformanceClass {
        Strict = "strict",
        Transitional = "transitional",
    }
);

token_enum!(
    SlideSizeType {
        Screen4x3 = "screen4x3",
        Letter = "letter",
        A4 = "A4",
        Mm35 = "35mm",
        Overhead = "overhead",
        Banner = "banner",
        Custom = "custom",
        Ledger = "ledger",
        A3 = "A3",
        B4Iso = "B4ISO",
        B5Iso = "B5ISO",
        B4Jis = "B4JIS",
        B5Jis = "B5JIS",
        HagakiCard = "hagakiCard",
        Screen16x9 = "screen16x9",
        Screen16x10 = "screen16x10",
    }
);

token_enum!(
    PhotoAlbumLayout {
        FitToSlide = "fitToSlide",
        Pic1 = "1pic",
        Pic2 = "2pic",
        Pic4 = "4pic",
        Pic1Title = "1picTitle",
        Pic2Title = "2picTitle",
        Pic4Title = "4picTitle",
    }
);

token_enum!(
    PhotoAlbumFrameShape {
        FrameStyle1 = "frameStyle1",
        FrameStyle2 = "frameStyle2",
        FrameStyle3 = "frameStyle3",
        FrameStyle4 = "frameStyle4",
        FrameStyle5 = "frameStyle5",
        FrameStyle6 = "frameStyle6",
        FrameStyle7 = "frameStyle7",
    }
);

token_enum!(
    CryptProvider {
        RsaAes = "rsaAES",
        RsaFull = "rsaFull",
        Custom = "custom",
    }
);

token_enum!(
    AlgorithmClass {
        Hash = "hash",
        Custom = "custom",
    }
);

token_enum!(
    AlgorithmType {
        TypeAny = "typeAny",
        Custom = "custom",
    }
);

token_enum!(
    WebColorType {
        None = "none",
        Browser = "browser",
        PresentationText = "presentationText",
        PresentationAccent = "presentationAccent",
        WhiteTextOnBlack = "whiteTextOnBlack",
        BlackTextOnWhite = "blackTextOnWhite",
    }
);

token_enum!(
    WebScreenSize {
        S544x376 = "544x376",
        S640x480 = "640x480",
        S720x512 = "720x512",
        S800x600 = "800x600",
        S1024x768 = "1024x768",
        S1152x882 = "1152x882",
        S1152x900 = "1152x900",
        S1280x1024 = "1280x1024",
        S1600x1200 = "1600x1200",
        S1800x1400 = "1800x1400",
        S1920x1200 = "1920x1200",
    }
);

token_enum!(
    PrintWhat {
        Slides = "slides",
        Handouts1 = "handouts1",
        Handouts2 = "handouts2",
        Handouts3 = "handouts3",
        Handouts4 = "handouts4",
        Handouts6 = "handouts6",
        Handouts9 = "handouts9",
        Notes = "notes",
        Outline = "outline",
    }
);

token_enum!(
    PrintColorMode {
        Bw = "bw",
        Gray = "gray",
        Clr = "clr",
    }
);

token_enum!(
    SplitterBarState {
        Minimized = "minimized",
        Restored = "restored",
        Maximized = "maximized",
    }
);

token_enum!(
    ViewType {
        SldView = "sldView",
        SldMasterView = "sldMasterView",
        NotesView = "notesView",
        HandoutView = "handoutView",
        NotesMasterView = "notesMasterView",
        OutlineView = "outlineView",
        SldSorterView = "sldSorterView",
        SldThumbnailView = "sldThumbnailView",
    }
);

token_enum!(
    Direction {
        Horz = "horz",
        Vert = "vert",
    }
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideId {
    pub id: u32,
    pub rel_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideMasterId {
    pub id: Option<u32>,
    pub rel_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlideSize {
    pub cx: i32,
    pub cy: i32,
    pub size_type: Option<SlideSizeType>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PositiveSize {
    pub cx: i64,
    pub cy: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextFont {
    pub typeface: String,
    pub panose: Option<String>,
    pub pitch_family: Option<i8>,
    pub charset: Option<i8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedFont {
    pub font: TextFont,
    pub regular: Option<String>,
    pub bold: Option<String>,
    pub italic: Option<String>,
    pub bold_italic: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomShow {
    pub name: String,
    pub id: u32,
    pub slides: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PhotoAlbum {
    pub bw: Option<bool>,
    pub show_captions: Option<bool>,
    pub layout: Option<PhotoAlbumLayout>,
    pub frame: Option<PhotoAlbumFrameShape>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomerDataList {
    pub customer_data: Vec<String>,
    pub tags: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kinsoku {
    pub lang: Option<String>,
    pub invalid_start_chars: String,
    pub invalid_end_chars: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModifyVerifier {
    pub algorithm_name: Option<String>,
    pub hash_value: Option<String>,
    pub salt_value: Option<String>,
    pub spin_value: Option<u32>,
    pub crypt_provider_type: Option<CryptProvider>,
    pub crypt_algorithm_class: Option<AlgorithmClass>,
    pub crypt_algorithm_type: Option<AlgorithmType>,
    pub crypt_algorithm_sid: Option<u32>,
    pub spin_count: Option<u32>,
    pub salt_data: Option<String>,
    pub hash_data: Option<String>,
    pub crypt_provider: Option<String>,
    pub alg_id_ext: Option<u32>,
    pub alg_id_ext_source: Option<String>,
    pub crypt_provider_type_ext: Option<u32>,
    pub crypt_provider_type_ext_source: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Presentation {
    pub server_zoom: Option<Percentage>,
    pub first_slide_num: Option<i32>,
    pub show_special_pls_on_title_sld: Option<bool>,
    pub rtl: Option<bool>,
    pub remove_personal_info_on_save: Option<bool>,
    pub compat_mode: Option<bool>,
    pub strict_first_and_last_chars: Option<bool>,
    pub embed_true_type_fonts: Option<bool>,
    pub save_subset_fonts: Option<bool>,
    pub auto_compress_pictures: Option<bool>,
    pub bookmark_id_seed: Option<u32>,
    pub conformance: Option<ConformanceClass>,
    pub slide_masters: Option<Vec<SlideMasterId>>,
    pub notes_masters: Option<Vec<String>>,
    pub handout_masters: Option<Vec<String>>,
    pub slides: Option<Vec<SlideId>>,
    pub slide_size: Option<SlideSize>,
    pub notes_size: Option<PositiveSize>,
    pub smart_tags: Option<String>,
    pub embedded_fonts: Option<Vec<EmbeddedFont>>,
    pub custom_shows: Option<Vec<CustomShow>>,
    pub photo_album: Option<PhotoAlbum>,
    pub customer_data: Option<CustomerDataList>,
    pub sections: Option<crate::slides::model::section::SectionList>,
    pub default_text_style: Option<crate::slides::model::text::TextListStyle>,
    pub kinsoku: Option<Kinsoku>,
    pub modify_verifier: Option<ModifyVerifier>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideListChoice {
    All,
    Range { start: u32, end: u32 },
    CustomShow(u32),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HtmlPublishProperties {
    pub show_speaker_notes: Option<bool>,
    pub target: Option<String>,
    pub title: Option<String>,
    pub rel_id: Option<String>,
    pub slide_list: Option<SlideListChoice>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebProperties {
    pub show_animation: Option<bool>,
    pub resize_graphics: Option<bool>,
    pub allow_png: Option<bool>,
    pub rely_on_vml: Option<bool>,
    pub organize_in_folders: Option<bool>,
    pub use_long_filenames: Option<bool>,
    pub image_size: Option<WebScreenSize>,
    pub encoding: Option<String>,
    pub color: Option<WebColorType>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PrintProperties {
    pub print_what: Option<PrintWhat>,
    pub color_mode: Option<PrintColorMode>,
    pub hidden_slides: Option<bool>,
    pub scale_to_fit_paper: Option<bool>,
    pub frame_slides: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowType {
    Present,
    Browse { show_scrollbar: Option<bool> },
    Kiosk { restart: Option<u32> },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShowProperties {
    pub loop_show: Option<bool>,
    pub show_narration: Option<bool>,
    pub show_animation: Option<bool>,
    pub use_timings: Option<bool>,
    pub show_type: Option<ShowType>,
    pub slide_list: Option<SlideListChoice>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresentationProperties {
    pub html_publish: Option<HtmlPublishProperties>,
    pub web: Option<WebProperties>,
    pub print: Option<PrintProperties>,
    pub show: Option<ShowProperties>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalViewPortion {
    pub size: Percentage,
    pub auto_adjust: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NormalViewProperties {
    pub show_outline_icons: Option<bool>,
    pub snap_vert_splitter: Option<bool>,
    pub vert_bar_state: Option<SplitterBarState>,
    pub horz_bar_state: Option<SplitterBarState>,
    pub prefer_single_view: Option<bool>,
    pub restored_left: Option<NormalViewPortion>,
    pub restored_top: Option<NormalViewPortion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    pub n: i64,
    pub d: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale {
    pub x: Ratio,
    pub y: Ratio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: Coordinate,
    pub y: Coordinate,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CommonViewProperties {
    pub var_scale: Option<bool>,
    pub scale: Option<Scale>,
    pub origin: Option<Point>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Guide {
    pub orient: Option<Direction>,
    pub pos: Option<Coordinate>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommonSlideViewProperties {
    pub snap_to_grid: Option<bool>,
    pub snap_to_objects: Option<bool>,
    pub show_guides: Option<bool>,
    pub common: Option<CommonViewProperties>,
    pub guides: Option<Vec<Guide>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineSlide {
    pub rel_id: String,
    pub collapse: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutlineViewProperties {
    pub common: Option<CommonViewProperties>,
    pub slides: Option<Vec<OutlineSlide>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SorterViewProperties {
    pub show_formatting: Option<bool>,
    pub common: Option<CommonViewProperties>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ViewProperties {
    pub last_view: Option<ViewType>,
    pub show_comments: Option<bool>,
    pub normal: Option<NormalViewProperties>,
    pub slide: Option<CommonSlideViewProperties>,
    pub outline: Option<OutlineViewProperties>,
    pub notes_text: Option<CommonViewProperties>,
    pub sorter: Option<SorterViewProperties>,
    pub notes: Option<CommonSlideViewProperties>,
    pub grid_spacing: Option<PositiveSize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Deck {
    pub presentation: Presentation,
    pub presentation_properties: Option<PresentationProperties>,
    pub view_properties: Option<ViewProperties>,
    pub properties: DocumentProperties,
}
