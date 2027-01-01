pub trait Lexical: Sized {
    fn parse_lexical(s: &str) -> Option<Self>;
    fn to_lexical(&self) -> String;
}

pub fn trim_xml(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\r', '\n'])
}

impl Lexical for String {
    fn parse_lexical(s: &str) -> Option<Self> {
        Some(s.to_owned())
    }
    fn to_lexical(&self) -> String {
        self.clone()
    }
}

impl Lexical for bool {
    fn parse_lexical(s: &str) -> Option<Self> {
        match trim_xml(s) {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        }
    }
    fn to_lexical(&self) -> String {
        if *self { "1" } else { "0" }.to_owned()
    }
}

macro_rules! lexical_int {
    ($($t:ty),*) => {$(
        impl Lexical for $t {
            fn parse_lexical(s: &str) -> Option<Self> {
                trim_xml(s).parse().ok()
            }
            fn to_lexical(&self) -> String {
                self.to_string()
            }
        }
    )*};
}
lexical_int!(i8, i16, i32, i64, u8, u16, u32, u64);

macro_rules! float_value {
    ($(#[$doc:meta])* $name:ident, $t:ty) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy)]
        pub struct $name($t);

        impl $name {
            pub fn new(value: $t) -> Self {
                Self(if value.is_nan() { <$t>::NAN } else { value })
            }
            pub fn get(self) -> $t {
                self.0
            }
        }

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.0.to_bits() == other.0.to_bits()
            }
        }
        impl Eq for $name {}

        impl Lexical for $name {
            fn parse_lexical(s: &str) -> Option<Self> {
                let s = trim_xml(s);
                match s {
                    "INF" | "+INF" => return Some(Self(<$t>::INFINITY)),
                    "-INF" => return Some(Self(<$t>::NEG_INFINITY)),
                    "NaN" => return Some(Self(<$t>::NAN)),
                    _ => {}
                }
                if !s
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
                {
                    return None;
                }
                s.parse().ok().map(Self)
            }
            fn to_lexical(&self) -> String {
                if self.0.is_nan() {
                    "NaN".to_owned()
                } else if self.0.is_infinite() {
                    if self.0 > 0.0 { "INF" } else { "-INF" }.to_owned()
                } else {
                    self.0.to_string()
                }
            }
        }
    };
}
float_value!(Float32, f32);
float_value!(Float64, f64);

macro_rules! token_enum {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $token:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $(#[doc = concat!("`", $token, "`")] $variant,)+
        }

        impl $crate::slides::model::properties::Lexical for $name {
            fn parse_lexical(s: &str) -> Option<Self> {
                match $crate::slides::model::properties::trim_xml(s) {
                    $($token => Some(Self::$variant),)+
                    _ => None,
                }
            }
            fn to_lexical(&self) -> String {
                match self {
                    $(Self::$variant => $token,)+
                }
                .to_owned()
            }
        }
    };
}
pub(crate) use token_enum;

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn digits(s: &str, n: usize) -> Option<(u32, &str)> {
    let head = s.get(..n)?;
    if !head.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((head.parse().ok()?, &s[n..]))
}

fn parse_zone(s: &str) -> Option<()> {
    match s.as_bytes().first() {
        None => Some(()),
        Some(b'Z') if s.len() == 1 => Some(()),
        Some(b'+' | b'-') => {
            let (hh, rest) = digits(&s[1..], 2)?;
            let rest = rest.strip_prefix(':')?;
            let (mm, rest) = digits(rest, 2)?;
            (rest.is_empty() && hh <= 14 && mm <= 59).then_some(())
        }
        _ => None,
    }
}

fn parse_time(s: &str) -> Option<()> {
    let (hh, rest) = digits(s, 2)?;
    let rest = rest.strip_prefix(':')?;
    let (mm, rest) = digits(rest, 2)?;
    if hh > 23 || mm > 59 {
        return None;
    }
    let Some(rest) = rest.strip_prefix(':') else {
        return parse_zone(rest);
    };
    let (ss, rest) = digits(rest, 2)?;
    if ss > 60 {
        return None;
    }
    let rest = match rest.strip_prefix('.') {
        Some(frac) => {
            let n = frac.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            &frac[n..]
        }
        None => rest,
    };
    parse_zone(rest)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct W3cDateTime(String);

impl W3cDateTime {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_full_date_time(s: &str) -> bool {
        Self::parse_lexical(s).is_some() && trim_xml(s).contains('T')
    }
}

impl Lexical for W3cDateTime {
    fn parse_lexical(s: &str) -> Option<Self> {
        let s = trim_xml(s);
        let (year, rest) = digits(s, 4)?;
        if rest.is_empty() {
            return Some(Self(s.to_owned()));
        }
        let (month, rest) = digits(rest.strip_prefix('-')?, 2)?;
        if !(1..=12).contains(&month) {
            return None;
        }
        if rest.is_empty() {
            return Some(Self(s.to_owned()));
        }
        let (day, rest) = digits(rest.strip_prefix('-')?, 2)?;
        if day == 0 || day > days_in_month(year, month) {
            return None;
        }
        if rest.is_empty() {
            return Some(Self(s.to_owned()));
        }
        parse_time(rest.strip_prefix('T')?)?;
        Some(Self(s.to_owned()))
    }
    fn to_lexical(&self) -> String {
        self.0.clone()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyword {
    pub lang: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keywords {
    pub lang: Option<String>,
    pub text: String,
    pub values: Vec<Keyword>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreProperties {
    pub category: Option<String>,
    pub content_status: Option<String>,
    pub created: Option<W3cDateTime>,
    pub creator: Option<String>,
    pub description: Option<String>,
    pub identifier: Option<String>,
    pub keywords: Option<Keywords>,
    pub language: Option<String>,
    pub last_modified_by: Option<String>,
    pub last_printed: Option<W3cDateTime>,
    pub modified: Option<W3cDateTime>,
    pub revision: Option<String>,
    pub subject: Option<String>,
    pub title: Option<String>,
    pub version: Option<String>,
}

token_enum!(
    VectorBaseType {
        Variant = "variant",
        I1 = "i1",
        I2 = "i2",
        I4 = "i4",
        I8 = "i8",
        Ui1 = "ui1",
        Ui2 = "ui2",
        Ui4 = "ui4",
        Ui8 = "ui8",
        R4 = "r4",
        R8 = "r8",
        Lpstr = "lpstr",
        Lpwstr = "lpwstr",
        Bstr = "bstr",
        Date = "date",
        Filetime = "filetime",
        Bool = "bool",
        Cy = "cy",
        Error = "error",
        Clsid = "clsid",
    }
);

token_enum!(
    ArrayBaseType {
        Variant = "variant",
        I1 = "i1",
        I2 = "i2",
        I4 = "i4",
        Int = "int",
        Ui1 = "ui1",
        Ui2 = "ui2",
        Ui4 = "ui4",
        Uint = "uint",
        R4 = "r4",
        R8 = "r8",
        Decimal = "decimal",
        Bstr = "bstr",
        Date = "date",
        Bool = "bool",
        Error = "error",
        Cy = "cy",
    }
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VtVector {
    pub base_type: VectorBaseType,
    pub items: Vec<Variant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VtArray {
    pub lower_bound: i32,
    pub upper_bound: i32,
    pub base_type: ArrayBaseType,
    pub items: Vec<Variant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Variant {
    Variant(Box<Variant>),
    Vector(VtVector),
    Array(VtArray),
    Blob(String),
    OBlob(String),
    Empty,
    Null,
    I1(i8),
    I2(i16),
    I4(i32),
    I8(i64),
    Int(i32),
    Ui1(u8),
    Ui2(u16),
    Ui4(u32),
    Ui8(u64),
    Uint(u32),
    R4(Float32),
    R8(Float64),
    Decimal(String),
    Lpstr(String),
    Lpwstr(String),
    Bstr(String),
    Date(String),
    Filetime(String),
    Bool(bool),
    Cy(String),
    Error(String),
    Stream(String),
    OStream(String),
    Storage(String),
    OStorage(String),
    Vstream {
        version: Option<String>,
        data: String,
    },
    Clsid(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppProperties {
    pub template: Option<String>,
    pub manager: Option<String>,
    pub company: Option<String>,
    pub pages: Option<i32>,
    pub words: Option<i32>,
    pub characters: Option<i32>,
    pub presentation_format: Option<String>,
    pub lines: Option<i32>,
    pub paragraphs: Option<i32>,
    pub slides: Option<i32>,
    pub notes: Option<i32>,
    pub total_time: Option<i32>,
    pub hidden_slides: Option<i32>,
    pub mm_clips: Option<i32>,
    pub scale_crop: Option<bool>,
    pub heading_pairs: Option<VtVector>,
    pub titles_of_parts: Option<VtVector>,
    pub links_up_to_date: Option<bool>,
    pub characters_with_spaces: Option<i32>,
    pub shared_doc: Option<bool>,
    pub hyperlink_base: Option<String>,
    pub hlinks: Option<VtVector>,
    pub hyperlinks_changed: Option<bool>,
    pub dig_sig: Option<String>,
    pub application: Option<String>,
    pub app_version: Option<String>,
    pub doc_security: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomProperty {
    pub fmtid: String,
    pub pid: i32,
    pub name: Option<String>,
    pub link_target: Option<String>,
    pub value: Option<Variant>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomProperties {
    pub properties: Vec<CustomProperty>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentProperties {
    pub core: Option<CoreProperties>,
    pub app: Option<AppProperties>,
    pub custom: Option<CustomProperties>,
}
