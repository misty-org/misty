use crate::sheets::eval::{Recalculated, Recalculator, recalculate, recalculate_cancellable};
use crate::sheets::export::{ExportError, PackageKind, write_workbook_as};
use crate::sheets::formula::parse;
use crate::sheets::formula::stored::Origin;
use crate::sheets::import::{ImportError, import_package_cancellable};
use crate::sheets::io::entry;
use crate::sheets::io::{IoError, read_delimited, write_delimited};
use crate::sheets::layout::print::PrintContext;
use crate::sheets::layout::{DisplayList, Freeze, GridGeometry, Viewport, layout_tile, panes};
use crate::sheets::model::{Author, AuthorId, Id, Workbook};
use crate::sheets::render::pdf::{
    GlyphReport, PdfBand, PdfFurniture, PdfMetadata, PdfPage, write_pdf,
};
use crate::sheets::render::{
    ImageSource, PanePaint, RenderError, render_panes_png_with_images, render_tile_png,
};
use crate::sheets::transaction::{
    Axis, History, Operation, SheetFields, TxnError, WouldDiscard, apply, restore,
    undo_would_discard, written_cells,
};

pub use crate::sheets::import::vba::{VbaError, VbaModule, VbaModuleKind, VbaProject};
pub use crate::sheets::import::{
    CompatibilityEntry, CompatibilityReport, ModelOutcome, RetentionOutcome,
};
pub use crate::sheets::layout::Viewport as GridViewport;
pub use crate::sheets::model::{Cell, CellRef, CellValue, Sheet, SheetId, Style};
pub use crate::sheets::render::{ImageReport, UndrawnImage, UndrawnReason};
pub use crate::sheets::transaction::restore::{RestoreReport, Unexpressed};
pub use crate::sheets::transaction::version::{
    Captured, RetentionPolicy, Version, VersionError, VersionId, VersionKind, VersionSnapshot,
    VersionStore,
};
pub use crate::sheets::transaction::{Operation as EditOperation, SheetMetadata};

pub use crate::sheets::ooxml::OoxmlLimits;

pub const SIGNATURE_REMOVED: &str = "signature/removed";

pub const SIGNATURE_REMOVED_MESSAGE: &str =
    "The digital signature was removed because the workbook changed; re-sign it in Excel.";

const SESSION_NAMESPACE: u64 = 0x5345_5300_0000_0000;

const DELIMITED_SHEET: usize = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SessionFormat {
    #[default]
    Xlsx,
    Xlsm,
    Delimited(u8),
    Ods,
}

impl SessionFormat {
    #[must_use]
    pub fn for_extension(ext: &str) -> Option<Self> {
        if ext.eq_ignore_ascii_case("xlsx") {
            return Some(Self::Xlsx);
        }
        if ext.eq_ignore_ascii_case("xlsm") {
            return Some(Self::Xlsm);
        }
        if ext.eq_ignore_ascii_case("ods") {
            return Some(Self::Ods);
        }
        crate::sheets::io::delimiter_for_extension(ext).map(Self::Delimited)
    }

    #[must_use]
    pub fn for_bytes(bytes: &[u8]) -> Option<Self> {
        match crate::sheets::io::detect(bytes)? {
            crate::sheets::io::Detected::Xlsx => Some(Self::Xlsx),
            crate::sheets::io::Detected::Ods => Some(Self::Ods),
            crate::sheets::io::Detected::Delimited(sep) => Some(Self::Delimited(sep)),
        }
    }

    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Xlsm => "xlsm",
            Self::Ods => "ods",
            Self::Delimited(crate::sheets::io::COMMA) => "csv",
            Self::Delimited(crate::sheets::io::TAB) => "tsv",
            Self::Delimited(crate::sheets::io::PIPE) => "psv",
            Self::Delimited(_) => "txt",
        }
    }

    #[must_use]
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Xlsm => "application/vnd.ms-excel.sheet.macroEnabled.12",
            Self::Ods => "application/vnd.oasis.opendocument.spreadsheet",
            Self::Delimited(crate::sheets::io::COMMA) => "text/csv;charset=utf-8",
            Self::Delimited(crate::sheets::io::TAB) => "text/tab-separated-values;charset=utf-8",
            Self::Delimited(_) => "text/plain;charset=utf-8",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CalculationMode {
    #[default]
    Automatic,
    Manual,
}

impl CalculationMode {
    #[must_use]
    pub fn from_token(token: &str) -> Self {
        match token {
            "manual" => Self::Manual,
            _ => Self::Automatic,
        }
    }

    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Environment {
    pub now: f64,
    pub seed: u64,
}

#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct SessionConfig {
    pub limits: OoxmlLimits,
    pub calculation: Option<CalculationMode>,
    pub environment: Environment,
    pub undo_depth: Option<usize>,
    pub read_only: bool,
}

impl SessionConfig {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_undo_depth(mut self, depth: usize) -> Self {
        self.undo_depth = Some(depth);
        self
    }

    #[must_use]
    pub fn with_calculation(mut self, mode: CalculationMode) -> Self {
        self.calculation = Some(mode);
        self
    }

    #[must_use]
    pub fn with_environment(mut self, environment: Environment) -> Self {
        self.environment = environment;
        self
    }

    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum SdkError {
    Import(ImportError),
    Io(IoError),
    Ods(crate::sheets::ods::OdsError),
    Export(ExportError),
    Render(RenderError),
    Edit(TxnError),
    ReadOnly,
    Model(crate::sheets::model::ModelError),
    UndoWouldDiscard(WouldDiscard),
    Version(VersionError),
    NoSuchVersion(VersionId),
    Formula(String),
}

impl core::fmt::Display for SdkError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SdkError::Import(e) => write!(f, "{e}"),
            SdkError::Io(e) => write!(f, "{e}"),
            SdkError::Ods(e) => write!(f, "{e}"),
            SdkError::Export(e) => write!(f, "{e}"),
            SdkError::Render(e) => write!(f, "{e}"),
            SdkError::Edit(e) => write!(f, "{e}"),
            SdkError::Model(e) => write!(f, "{e}"),
            SdkError::ReadOnly => f.write_str("this workbook is open for reading only"),
            SdkError::Formula(e) => write!(f, "not a formula: {e}"),
            SdkError::Version(e) => write!(f, "{e}"),
            SdkError::NoSuchVersion(id) => {
                write!(f, "there is no version {id} in this document's history")
            }
            SdkError::UndoWouldDiscard(what) => {
                let (line, kind) = match what.axis {
                    Axis::Row => (what.at + 1, if what.count == 1 { "row" } else { "rows" }),
                    Axis::Col => (
                        what.at + 1,
                        if what.count == 1 { "column" } else { "columns" },
                    ),
                };
                write!(
                    f,
                    "undo would remove {} {kind} starting at {line}, and somebody has since \
                     put data there ({} cell{}). Undo it from their end, or clear the {kind} first.",
                    what.count,
                    what.cells,
                    if what.cells == 1 { "" } else { "s" },
                )
            }
        }
    }
}

impl std::error::Error for SdkError {}

impl From<crate::sheets::model::ModelError> for SdkError {
    fn from(e: crate::sheets::model::ModelError) -> Self {
        SdkError::Model(e)
    }
}

impl From<ImportError> for SdkError {
    fn from(e: ImportError) -> Self {
        SdkError::Import(e)
    }
}
impl From<IoError> for SdkError {
    fn from(e: IoError) -> Self {
        SdkError::Io(e)
    }
}
impl From<crate::sheets::ods::OdsError> for SdkError {
    fn from(e: crate::sheets::ods::OdsError) -> Self {
        SdkError::Ods(e)
    }
}
impl From<ExportError> for SdkError {
    fn from(e: ExportError) -> Self {
        SdkError::Export(e)
    }
}
impl From<RenderError> for SdkError {
    fn from(e: RenderError) -> Self {
        SdkError::Render(e)
    }
}
impl From<TxnError> for SdkError {
    fn from(e: TxnError) -> Self {
        SdkError::Edit(e)
    }
}
impl From<VersionError> for SdkError {
    fn from(e: VersionError) -> Self {
        SdkError::Version(e)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Restored {
    pub report: RestoreReport,
    pub restored_from: VersionId,
    pub preserved: Option<VersionId>,
}

#[derive(Debug)]
pub struct WorkbookSession {
    workbook: Workbook,
    history: History,
    author: Option<AuthorId>,
    report: CompatibilityReport,
    config: SessionConfig,
    calculation: CalculationMode,
    format: SessionFormat,
    stale: bool,
    recalc: Recalculator,
    source: Option<Vec<u8>>,
    views: PersonalViews,
    versions: VersionStore,
}

fn is_text_format(code: &str) -> bool {
    let trimmed = code.trim();
    !trimmed.is_empty() && !trimmed.contains(';') && trimmed.contains('@')
}

fn keeps_format(code: &str, kind: entry::Kind) -> bool {
    use entry::Kind;
    let date = crate::sheets::io::is_date_format(code);
    match kind {
        Kind::Plain | Kind::Bool | Kind::Grouped | Kind::Fraction | Kind::Scientific => true,
        Kind::Percent => code.contains('%'),
        Kind::Currency => code.contains('$'),
        Kind::Date | Kind::DateTime => date,
        Kind::Time => date && code.contains(['h', 'H', 's', 'S']),
    }
}

fn has_leading_zero(input: &str) -> bool {
    let digits = input.strip_prefix(['+', '-']).unwrap_or(input);
    let mut chars = digits.chars();
    chars.next() == Some('0') && chars.next().is_some_and(|c| c.is_ascii_digit())
}

impl WorkbookSession {
    pub fn blank() -> Self {
        Self::blank_with(SessionConfig::new())
    }

    #[must_use]
    pub fn with_sheet() -> Self {
        Self::with_sheet_from(SessionConfig::new())
    }

    #[must_use]
    pub fn with_sheet_from(config: SessionConfig) -> Self {
        let mut session = Self::blank_with(config);
        session.workbook_mut().sheets.push(Sheet::new(
            SheetId(Id::from_parts(SESSION_NAMESPACE, 2)),
            "Sheet1",
        ));
        session
    }

    pub fn blank_with(config: SessionConfig) -> Self {
        let mut workbook = Workbook::new(Id::from_parts(SESSION_NAMESPACE, 1));
        apply_environment(&mut workbook, &config);
        Self {
            author: None,
            calculation: config.calculation.unwrap_or_default(),
            history: History::with_depth(config.undo_depth),
            workbook,
            report: CompatibilityReport::default(),
            config,
            stale: false,
            recalc: Recalculator::new(),
            views: PersonalViews::new(),
            versions: VersionStore::new(),
            format: SessionFormat::Xlsx,
            source: None,
        }
    }

    pub fn from_workbook(workbook: Workbook) -> Self {
        Self::from_workbook_with(workbook, SessionConfig::new())
    }

    pub fn from_workbook_with(mut workbook: Workbook, config: SessionConfig) -> Self {
        apply_environment(&mut workbook, &config);
        recalculate(&mut workbook);
        Self {
            author: None,
            calculation: config.calculation.unwrap_or_default(),
            history: History::with_depth(config.undo_depth),
            workbook,
            report: CompatibilityReport::default(),
            config,
            stale: false,
            recalc: Recalculator::new(),
            views: PersonalViews::new(),
            versions: VersionStore::new(),
            format: SessionFormat::Xlsx,
            source: None,
        }
    }

    pub fn open(bytes: Vec<u8>) -> Result<Self, SdkError> {
        Self::open_with(bytes, SessionConfig::new())
    }

    pub fn open_with(bytes: Vec<u8>, config: SessionConfig) -> Result<Self, SdkError> {
        Self::open_cancellable(bytes, config, &crate::sheets::model::Never)
    }

    pub fn open_cancellable(
        bytes: Vec<u8>,
        config: SessionConfig,
        cancel: &dyn crate::sheets::model::Cancel,
    ) -> Result<Self, SdkError> {
        let source = bytes.clone();
        let outcome = import_package_cancellable(bytes, config.limits, cancel)?;
        let mut workbook = outcome.workbook;
        let mut report = outcome.report;
        report_uncomputable(&workbook, &mut report);
        apply_environment(&mut workbook, &config);
        autofilter::reconcile_filters_after_load(&mut workbook);
        let calculation = config
            .calculation
            .unwrap_or_else(|| file_calculation_mode(&workbook));
        if calculation == CalculationMode::Automatic {
            recalculate(&mut workbook);
        }
        Ok(Self {
            author: None,
            workbook,
            history: History::with_depth(config.undo_depth),
            report,
            config,
            calculation,
            stale: false,
            recalc: Recalculator::new(),
            views: PersonalViews::new(),
            versions: VersionStore::new(),
            format: SessionFormat::Xlsx,
            source: Some(source),
        })
    }

    pub fn open_as(bytes: Vec<u8>, format: SessionFormat) -> Result<Self, SdkError> {
        Self::open_as_with(bytes, format, SessionConfig::new())
    }

    pub fn open_as_with(
        bytes: Vec<u8>,
        format: SessionFormat,
        config: SessionConfig,
    ) -> Result<Self, SdkError> {
        Self::open_as_cancellable(bytes, format, config, &crate::sheets::model::Never)
    }

    pub fn open_as_cancellable(
        bytes: Vec<u8>,
        format: SessionFormat,
        config: SessionConfig,
        cancel: &dyn crate::sheets::model::Cancel,
    ) -> Result<Self, SdkError> {
        match format {
            SessionFormat::Xlsx => Self::open_cancellable(bytes, config, cancel),
            SessionFormat::Xlsm => {
                let mut session = Self::open_cancellable(bytes, config, cancel)?;
                session.format = SessionFormat::Xlsm;
                Ok(session)
            }
            SessionFormat::Ods => Self::open_ods_with(bytes, config),
            SessionFormat::Delimited(delimiter) => {
                Self::open_delimited_with(bytes, delimiter, config)
            }
        }
    }

    pub fn open_ods(bytes: Vec<u8>) -> Result<Self, SdkError> {
        Self::open_ods_with(bytes, SessionConfig::new())
    }

    pub fn open_ods_with(bytes: Vec<u8>, config: SessionConfig) -> Result<Self, SdkError> {
        let (mut workbook, report) = crate::sheets::ods::import_ods(&bytes)?;
        apply_environment(&mut workbook, &config);
        autofilter::reconcile_filters_after_load(&mut workbook);
        recalculate(&mut workbook);
        Ok(Self {
            author: None,
            calculation: config.calculation.unwrap_or_default(),
            history: History::with_depth(config.undo_depth),
            workbook,
            report,
            config,
            stale: false,
            recalc: Recalculator::new(),
            views: PersonalViews::new(),
            versions: VersionStore::new(),
            format: SessionFormat::Ods,
            source: Some(bytes),
        })
    }

    #[must_use]
    pub fn from_opened(
        workbook: Workbook,
        format: SessionFormat,
        report: CompatibilityReport,
        source: Option<Vec<u8>>,
        config: SessionConfig,
    ) -> Self {
        let calculation = match format {
            SessionFormat::Xlsx | SessionFormat::Xlsm => config
                .calculation
                .unwrap_or_else(|| file_calculation_mode(&workbook)),
            SessionFormat::Ods | SessionFormat::Delimited(_) => {
                config.calculation.unwrap_or_default()
            }
        };
        Self {
            author: None,
            calculation,
            history: History::with_depth(config.undo_depth),
            workbook,
            report,
            config,
            stale: false,
            recalc: Recalculator::new(),
            views: PersonalViews::new(),
            versions: VersionStore::new(),
            format,
            source,
        }
    }

    pub fn open_delimited(bytes: Vec<u8>, delimiter: u8) -> Result<Self, SdkError> {
        Self::open_delimited_with(bytes, delimiter, SessionConfig::new())
    }

    pub fn open_delimited_with(
        bytes: Vec<u8>,
        delimiter: u8,
        config: SessionConfig,
    ) -> Result<Self, SdkError> {
        let mut workbook = read_delimited(&bytes, delimiter)?;
        apply_environment(&mut workbook, &config);
        recalculate(&mut workbook);
        Ok(Self {
            author: None,
            calculation: config.calculation.unwrap_or_default(),
            history: History::with_depth(config.undo_depth),
            workbook,
            report: CompatibilityReport::default(),
            config,
            stale: false,
            recalc: Recalculator::new(),
            views: PersonalViews::new(),
            versions: VersionStore::new(),
            format: SessionFormat::Delimited(delimiter),
            source: Some(bytes),
        })
    }

    pub fn config(&self) -> &SessionConfig {
        &self.config
    }

    pub fn calculation_mode(&self) -> CalculationMode {
        self.calculation
    }

    pub fn set_calculation_mode(&mut self, mode: CalculationMode) {
        self.calculation = mode;
        self.config.calculation = Some(mode);
        write_calculation_mode(&mut self.workbook, mode);
        if mode == CalculationMode::Automatic && self.stale {
            self.recalculate();
        }
    }

    pub fn needs_recalculation(&self) -> bool {
        self.stale
    }

    pub fn set_environment(&mut self, environment: Environment) {
        self.config.environment = environment;
        apply_environment(&mut self.workbook, &self.config);
        if self.calculation == CalculationMode::Automatic {
            recalculate(&mut self.workbook);
        } else {
            self.stale = true;
        }
    }

    pub fn stage_environment(&mut self, environment: Environment) {
        self.config.environment = environment;
        apply_environment(&mut self.workbook, &self.config);
        self.stale = true;
    }

    pub fn adopt_environment(&mut self, environment: Environment) {
        self.config.environment = environment;
        apply_environment(&mut self.workbook, &self.config);
        if self.calculation != CalculationMode::Automatic {
            self.stale = true;
        }
    }

    #[must_use]
    pub fn views(&self) -> &PersonalViews {
        &self.views
    }

    pub fn set_personal_filter(&mut self, sheet: usize, rows: BTreeSet<u32>) {
        self.views.set(sheet, rows);
    }

    pub fn clear_personal_view(&mut self, sheet: usize) {
        self.views.clear(sheet);
    }

    pub fn clear_all_personal_views(&mut self) {
        self.views.clear_all();
    }

    #[must_use]
    pub fn is_row_visible(&self, sheet: usize, row: u32) -> bool {
        let shared = self
            .workbook
            .sheets
            .get(sheet)
            .is_some_and(|s| s.is_row_hidden(row));
        !shared && !self.views.hides(sheet, row)
    }

    fn resequence_views(&mut self, op: &Operation) {
        if self.views.is_empty() {
            return;
        }
        match *op {
            Operation::Batch(ref ops) => {
                for member in ops {
                    self.resequence_views(member);
                }
            }
            Operation::InsertSheet { index, .. } => {
                self.views
                    .resequence(|at| Some(if at >= index { at + 1 } else { at }));
            }
            Operation::RemoveSheet { index } => {
                self.views.resequence(|at| match at.cmp(&index) {
                    std::cmp::Ordering::Equal => None,
                    std::cmp::Ordering::Greater => Some(at - 1),
                    std::cmp::Ordering::Less => Some(at),
                });
            }
            Operation::MoveSheet { from, to } => {
                self.views.resequence(|at| {
                    Some(if at == from {
                        to
                    } else if from < to && at > from && at <= to {
                        at - 1
                    } else if to < from && at >= to && at < from {
                        at + 1
                    } else {
                        at
                    })
                });
            }
            _ => {}
        }
    }

    pub fn workbook(&self) -> &Workbook {
        &self.workbook
    }

    #[must_use]
    pub fn vba_project(&self) -> Option<Result<VbaProject, VbaError>> {
        self.workbook
            .macro_project()
            .map(|part| crate::sheets::import::vba::decode_vba_project(&part.bytes))
    }

    pub fn compatibility_report(&self) -> &CompatibilityReport {
        &self.report
    }

    pub fn cell_input(&self, sheet: usize, at: CellRef) -> String {
        let wb = self.workbook();
        let Some(cell) = wb.sheets.get(sheet).and_then(|s| s.cells.get(at)) else {
            return String::new();
        };
        if let Some(handle) = cell.formula
            && let Some(expr) = wb.formula(handle)
        {
            return format!(
                "={}",
                crate::sheets::formula::print_at(
                    expr,
                    crate::sheets::formula::stored::Origin::at(at.row, at.col)
                )
            );
        }
        let style = cell.style.and_then(|id| wb.styles.get(id));
        // The apostrophe that made it text comes back too, or entering the cell
        // again would turn `'0123` into a number.
        let quote = if style.is_some_and(|style| style.quote_prefix) {
            "'"
        } else {
            ""
        };
        match &cell.value {
            CellValue::Empty => String::new(),
            CellValue::Number(n) => style
                .and_then(|style| style.number_format.as_deref())
                .filter(|code| crate::sheets::io::is_date_format(code) && !wb.date1904)
                .and_then(|code| self.date_input(sheet, at, *n, code))
                .unwrap_or_else(|| format!("{n}")),
            CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
            CellValue::Error(e) => e.to_string(),
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                format!("{quote}{}", wb.strings.get(*id).unwrap_or_default())
            }
        }
    }

    /// A date or a time as it can be typed again: the way the cell shows it if
    /// that reads back as the same moment, or else the ISO way. `05/03/2024`
    /// under `dd/mm/yyyy` would come back as 3 May, and `Mar 5` in this year.
    fn date_input(&self, sheet: usize, at: CellRef, serial: f64, code: &str) -> Option<String> {
        let plain = if serial.fract() == 0.0 {
            "yyyy-mm-dd"
        } else if serial < 1.0 {
            "hh:mm:ss"
        } else {
            "yyyy-mm-dd hh:mm:ss"
        };
        [code, plain]
            .into_iter()
            .map(|code| crate::sheets::layout::format_number(serial, code))
            .find(|text| {
                // Within a millisecond, as a time is a part of a day.
                self.typed_number(sheet, at, text)
                    .is_some_and(|read| (read - serial).abs() < 1e-8)
            })
    }

    pub fn input_edit(&mut self, sheet: usize, at: CellRef, input: &str) -> Operation {
        let existing_style = self
            .workbook()
            .sheets
            .get(sheet)
            .and_then(|s| s.cells.get(at))
            .and_then(|c| c.style);

        match self.classify_typed(sheet, at, input) {
            Typed::Clear => Operation::ClearCell { sheet, at },

            Typed::Quoted(body) => {
                let mut style = existing_style
                    .and_then(|id| self.workbook().styles.get(id))
                    .cloned()
                    .unwrap_or_default();
                style.quote_prefix = true;
                let style = self.workbook_mut().intern_style(style);
                let text = self.workbook_mut().intern_string(body);
                let mut cell = Cell::value(CellValue::InlineString(text));
                cell.style = Some(style);
                Operation::SetCell {
                    sheet,
                    at,
                    cell: Some(cell),
                }
            }

            Typed::Formula(expr) => {
                let handle = self
                    .workbook_mut()
                    .store_formula_at(expr, Origin::at(at.row, at.col));
                let mut cell = Cell::value(CellValue::Empty);
                cell.style = existing_style;
                cell.formula = Some(handle);
                Operation::SetCell {
                    sheet,
                    at,
                    cell: Some(cell),
                }
            }

            Typed::Entry(entry) => {
                if let Some(b) = entry.boolean {
                    return Operation::SetValue {
                        sheet,
                        at,
                        value: CellValue::Bool(b),
                    };
                }
                let current = existing_style
                    .and_then(|id| self.workbook().styles.get(id))
                    .and_then(|st| st.number_format.as_deref())
                    .filter(|code| {
                        !code.trim().is_empty() && !code.eq_ignore_ascii_case("general")
                    });
                if entry.format.is_none()
                    || current.is_some_and(|code| keeps_format(code, entry.kind))
                {
                    return Operation::SetValue {
                        sheet,
                        at,
                        value: CellValue::Number(entry.number),
                    };
                }
                let mut style = existing_style
                    .and_then(|id| self.workbook().styles.get(id))
                    .cloned()
                    .unwrap_or_default();
                style.number_format = entry.format;
                let style = self.workbook_mut().intern_style(style);
                let mut cell = Cell::value(CellValue::Number(entry.number));
                cell.style = Some(style);
                Operation::SetCell {
                    sheet,
                    at,
                    cell: Some(cell),
                }
            }

            Typed::Iso(serial, code) => {
                let keep = existing_style
                    .and_then(|id| self.workbook().styles.get(id))
                    .and_then(|st| st.number_format.as_deref())
                    .is_some_and(crate::sheets::io::is_date_format);
                let style = if keep {
                    existing_style
                } else {
                    let mut style = existing_style
                        .and_then(|id| self.workbook().styles.get(id))
                        .cloned()
                        .unwrap_or_default();
                    style.number_format = Some(code.to_owned());
                    Some(self.workbook_mut().intern_style(style))
                };
                let mut cell = Cell::value(CellValue::Number(serial));
                cell.style = style;
                Operation::SetCell {
                    sheet,
                    at,
                    cell: Some(cell),
                }
            }

            Typed::Number(n) => Operation::SetValue {
                sheet,
                at,
                value: CellValue::Number(n),
            },
            Typed::Text => Operation::SetValue {
                sheet,
                at,
                value: CellValue::InlineString(self.workbook_mut().intern_string(input)),
            },
        }
    }

    fn classify_typed<'i>(&self, sheet: usize, at: CellRef, input: &'i str) -> Typed<'i> {
        let trimmed = input.trim();
        if input.is_empty() {
            return Typed::Clear;
        }
        if let Some(body) = input.strip_prefix('\'') {
            return Typed::Quoted(body);
        }
        if let Some(body) = input.strip_prefix('=')
            && let Ok(expr) = parse(body)
        {
            return Typed::Formula(expr);
        }

        let text_formatted = self
            .workbook()
            .sheets
            .get(sheet)
            .and_then(|s| s.cells.get(at))
            .and_then(|c| c.style)
            .and_then(|id| self.workbook().styles.get(id))
            .and_then(|st| st.number_format.as_deref())
            .is_some_and(is_text_format);
        if text_formatted {
            return Typed::Text;
        }

        if let Some(entry) = entry::parse(trimmed, self.config.environment.now) {
            return Typed::Entry(entry);
        }

        if let Some((serial, code)) = crate::sheets::io::parse_iso_datetime(trimmed) {
            return Typed::Iso(serial, code);
        }

        match trimmed.parse::<f64>() {
            Ok(n) if n.is_finite() && !has_leading_zero(trimmed) => Typed::Number(n),
            _ => Typed::Text,
        }
    }

    #[must_use]
    pub fn typed_number(&self, sheet: usize, at: CellRef, input: &str) -> Option<f64> {
        match self.classify_typed(sheet, at, input) {
            Typed::Entry(entry) if entry.boolean.is_none() => Some(entry.number),
            Typed::Iso(serial, _) | Typed::Number(serial) => Some(serial),
            _ => None,
        }
    }

    #[must_use]
    pub fn operand_number(&self, text: &str) -> Option<f64> {
        let trimmed = text.trim();
        if let Some(entry) = entry::parse(trimmed, self.config.environment.now) {
            return entry.boolean.is_none().then_some(entry.number);
        }
        if let Some((serial, _)) = crate::sheets::io::parse_iso_datetime(trimmed) {
            return Some(serial);
        }
        trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
    }

    pub fn edit(&mut self, op: Operation) -> Result<(), SdkError> {
        if self.config.read_only {
            return Err(SdkError::ReadOnly);
        }
        let plan = recalc_plan(&op);
        self.resequence_views(&op);
        let attributed = self.author.map(|who| (who, written_cells(&op)));
        self.history.apply(&mut self.workbook, op)?;
        if let Some((who, cells)) = attributed {
            for (sheet, at) in cells {
                if let Some(sh) = self.workbook.sheets.get_mut(sheet) {
                    sh.attribution.insert(at, who);
                }
            }
        }
        self.source = None;
        if matches!(plan, RecalcPlan::Full) {
            self.recalc.invalidate();
        }
        if self.calculation == CalculationMode::Manual {
            self.stale |= !matches!(plan, RecalcPlan::Skip);
            return Ok(());
        }
        match plan {
            RecalcPlan::Skip => {}
            RecalcPlan::Cells(cells) => self.recalc.recalculate(&mut self.workbook, &cells),
            RecalcPlan::Full => recalculate(&mut self.workbook),
        }
        Ok(())
    }

    pub fn edits_applied(&self) -> u64 {
        self.history.edits_applied()
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    #[must_use]
    pub fn undo_mark(&self) -> u64 {
        self.history.undo_mark()
    }

    pub fn group_undo_since(&mut self, mark: u64) -> bool {
        self.history.group_since(mark)
    }

    pub fn set_undo_depth(&mut self, depth: Option<usize>) {
        self.config.undo_depth = depth;
        self.history.set_depth(depth);
    }

    pub fn set_active_sheet(&mut self, index: usize) -> bool {
        let sheets = &mut self.workbook.sheets;
        match sheets.get(index) {
            Some(s) if s.visibility == crate::sheets::model::SheetVisibility::Visible => {}
            _ => return false,
        }
        let mut changed = false;
        for (i, sheet) in sheets.iter_mut().enumerate() {
            let on = i == index;
            if sheet.view.tab_selected != on {
                sheet.view.tab_selected = on;
                changed = true;
            }
        }
        changed
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.history.undo_label()
    }

    pub fn redo_label(&self) -> Option<&'static str> {
        self.history.redo_label()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) -> Result<(), SdkError> {
        if let Some(next) = self.history.peek_undo()
            && let Some(blocked) = undo_would_discard(&self.workbook, next)
        {
            return Err(SdkError::UndoWouldDiscard(blocked));
        }
        let applied = self.history.undo(&mut self.workbook)?;
        if let Some(op) = &applied {
            self.resequence_views(op);
        }
        self.source = None;
        self.recalc.invalidate();
        self.recalculate_if_automatic();
        Ok(())
    }

    pub fn redo(&mut self) -> Result<(), SdkError> {
        let applied = self.history.redo(&mut self.workbook)?;
        if let Some(op) = &applied {
            self.resequence_views(op);
        }
        self.source = None;
        self.recalc.invalidate();
        self.recalculate_if_automatic();
        Ok(())
    }

    #[must_use]
    pub fn versions(&self) -> &VersionStore {
        &self.versions
    }

    pub fn versions_mut(&mut self) -> &mut VersionStore {
        &mut self.versions
    }

    pub fn set_author(&mut self, author: Option<Author>) {
        self.author = author.map(|a| self.workbook.authors.intern(a));
    }

    pub fn capture_version(
        &mut self,
        kind: VersionKind,
        name: Option<String>,
        captured_at_ms: i64,
    ) -> Result<Captured, SdkError> {
        Ok(self
            .versions
            .capture(&self.workbook, kind, name, captured_at_ms, 0)?)
    }

    pub fn plan_restore(&mut self, id: VersionId) -> Result<RestoreReport, SdkError> {
        let snapshot = self
            .versions
            .get(id)
            .ok_or(SdkError::NoSuchVersion(id))?
            .workbook()?;
        Ok(restore::plan(&mut self.workbook, &snapshot))
    }

    pub fn restore_version(&mut self, id: VersionId, at_ms: i64) -> Result<Restored, SdkError> {
        if self.config.read_only {
            return Err(SdkError::ReadOnly);
        }
        let snapshot = self
            .versions
            .get(id)
            .ok_or(SdkError::NoSuchVersion(id))?
            .workbook()?;
        let report = restore::plan(&mut self.workbook, &snapshot);
        if report.is_empty() {
            return Ok(Restored {
                report,
                restored_from: id,
                preserved: None,
            });
        }
        let preserved =
            self.versions
                .capture(&self.workbook, VersionKind::Saved, None, at_ms, 0)?;
        self.edit(report.op.clone())?;
        Ok(Restored {
            report,
            restored_from: id,
            preserved: Some(preserved.id),
        })
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn set_custom_functions(
        &mut self,
        specs: Vec<crate::sheets::model::CustomFunctionSpec>,
    ) -> Result<(), SdkError> {
        self.workbook
            .custom
            .register(specs)
            .map_err(|e| SdkError::Edit(TxnError::Invariant { reason: e.0 }))?;
        self.recalc.invalidate();
        self.recalculate_if_automatic();
        Ok(())
    }

    pub fn refresh_custom_functions(&mut self) {
        self.workbook.custom.clear_results();
        self.recalc.invalidate();
        self.recalculate_if_automatic();
    }

    pub fn take_custom_calls(&mut self) -> Vec<crate::sheets::model::PendingCustomCall> {
        self.workbook.custom.take_pending()
    }

    pub fn set_custom_results(
        &mut self,
        results: Vec<(u64, crate::sheets::model::CustomValue)>,
    ) -> usize {
        let mut cells = Vec::new();
        for (ticket, value) in results {
            if let Some((sheet, row, col)) = self.workbook.custom.resolve(ticket, value) {
                cells.push((sheet, CellRef::new(row, col)));
            }
        }
        let recognised = cells.len();
        cells.extend(
            self.workbook
                .custom
                .take_deferred()
                .into_iter()
                .map(|(sheet, row, col)| (sheet, CellRef::new(row, col))),
        );
        cells.retain(|(sheet, _)| *sheet < self.workbook.sheets.len());
        if cells.is_empty() {
            return recognised;
        }
        if self.calculation == CalculationMode::Manual {
            self.stale = true;
        } else {
            self.recalc.recalculate(&mut self.workbook, &cells);
        }
        recognised
    }

    pub fn recalculate(&mut self) {
        recalculate(&mut self.workbook);
        self.stale = false;
    }

    pub fn recalculate_cancellable(
        &mut self,
        cancel: &dyn crate::sheets::model::Cancel,
    ) -> Recalculated {
        let outcome = recalculate_cancellable(&mut self.workbook, cancel);
        self.stale = outcome != Recalculated::Fully;
        outcome
    }

    pub fn cell_display(&self, sheet: usize, at: CellRef) -> String {
        self.workbook
            .sheets
            .get(sheet)
            .and_then(|s| s.cells.get(at))
            .map(|cell| crate::sheets::layout::display_text(&self.workbook, cell))
            .unwrap_or_default()
    }

    fn recalculate_if_automatic(&mut self) {
        if self.calculation == CalculationMode::Automatic {
            self.recalculate();
        } else {
            self.stale = true;
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.config.read_only
    }

    pub fn config_mut(&mut self) -> &mut SessionConfig {
        &mut self.config
    }

    pub fn apply_raw(&mut self, op: Operation) -> Result<Operation, SdkError> {
        if self.config.read_only {
            return Err(SdkError::ReadOnly);
        }
        self.source = None;
        self.resequence_views(&op);
        self.recalc.invalidate();
        self.history.note_foreign_change();
        Ok(apply(&mut self.workbook, op)?)
    }

    pub fn workbook_mut(&mut self) -> &mut Workbook {
        self.source = None;
        self.recalc.invalidate();
        &mut self.workbook
    }

    fn geometry(&self, sheet_index: usize) -> GridGeometry {
        self.workbook
            .sheets
            .get(sheet_index)
            .map(GridGeometry::for_sheet)
            .unwrap_or_default()
    }

    pub fn render_png(
        &self,
        sheet_index: usize,
        viewport: &Viewport,
        dpi: u32,
    ) -> Result<Vec<u8>, SdkError> {
        let geometry = self.geometry(sheet_index);
        render_sheet_png(&self.workbook, sheet_index, &geometry, viewport, dpi)
    }

    pub fn export_pdf(&self, sheet_index: usize) -> Result<Vec<u8>, SdkError> {
        self.export_pdf_with_report(sheet_index).map(|(pdf, _)| pdf)
    }

    pub fn export_pdf_with_report(
        &self,
        sheet_index: usize,
    ) -> Result<(Vec<u8>, CompatibilityReport), SdkError> {
        self.export_pdf_with_context(sheet_index, &PrintContext::default())
    }

    pub fn export_pdf_with_context(
        &self,
        sheet_index: usize,
        ctx: &PrintContext<'_>,
    ) -> Result<(Vec<u8>, CompatibilityReport), SdkError> {
        let geometry = self.geometry(sheet_index);
        let title = self
            .workbook
            .sheets
            .get(sheet_index)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        sheet_pdf_with_context(&self.workbook, sheet_index, &geometry, &title, ctx)
    }

    pub fn pdf_font_needs(
        &self,
        sheet_index: usize,
    ) -> Result<Vec<(crate::sheets::render::cjk::Variant, String)>, SdkError> {
        let geometry = self.geometry(sheet_index);
        let (_, _, glyphs) = sheet_pdf_with_glyphs(
            &self.workbook,
            sheet_index,
            &geometry,
            "",
            &PrintContext::default(),
        )?;
        Ok(glyphs
            .wanted
            .into_iter()
            .map(|(variant, chars)| (variant, chars.into_iter().collect()))
            .collect())
    }

    #[must_use]
    pub fn format(&self) -> SessionFormat {
        self.format
    }

    #[must_use]
    pub fn format_loss(&self) -> CompatibilityReport {
        self.loss_writing(self.format)
    }

    #[must_use]
    pub fn loss_writing(&self, format: SessionFormat) -> CompatibilityReport {
        let mut report = match format {
            SessionFormat::Xlsx | SessionFormat::Xlsm => CompatibilityReport::default(),
            SessionFormat::Ods => crate::sheets::ods::export_loss(&self.workbook),
            SessionFormat::Delimited(_) => delimited_loss(&self.workbook, DELIMITED_SHEET),
        };
        custom_function_loss(&self.workbook, &mut report);
        if !self.writes_source_verbatim(format) {
            if !matches!(format, SessionFormat::Xlsx | SessionFormat::Xlsm) {
                let sheets = self
                    .workbook
                    .sheets
                    .iter()
                    .filter(|s| s.ext_lst.is_some())
                    .count();
                report.record_n(
                    "worksheet extensions (sparklines, x14 rules)",
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained,
                    sheets as u64,
                );
            }
            for entry in self.report.entries() {
                if entry.retention == RetentionOutcome::NotRetained
                    && entry.model != ModelOutcome::Mapped
                {
                    report.record_n(&entry.feature, entry.model, entry.retention, entry.count);
                }
            }
        }
        if !self.writes_source_verbatim(format) && self.workbook.is_signed() {
            report.record(
                SIGNATURE_REMOVED,
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }
        if format != SessionFormat::Xlsm
            && !self.writes_source_verbatim(format)
            && self.workbook.macro_project().is_some()
        {
            report.record(
                "macros (VBA project)",
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }
        report
    }

    fn writes_source_verbatim(&self, format: SessionFormat) -> bool {
        format == self.format && self.source.is_some()
    }

    pub fn save(&self) -> Result<Vec<u8>, SdkError> {
        self.save_as(self.format)
    }

    pub fn save_as(&self, format: SessionFormat) -> Result<Vec<u8>, SdkError> {
        if self.writes_source_verbatim(format)
            && let Some(source) = &self.source
        {
            return Ok(source.clone());
        }
        self.workbook.validate()?;
        match format {
            SessionFormat::Xlsx if self.workbook.macro_project().is_some() => {
                let mut demacroed = self.workbook.clone();
                demacroed.remove_macro_project();
                Ok(write_workbook_as(&demacroed, PackageKind::Workbook)?)
            }
            SessionFormat::Xlsx => Ok(write_workbook_as(&self.workbook, PackageKind::Workbook)?),
            SessionFormat::Xlsm => Ok(write_workbook_as(
                &self.workbook,
                PackageKind::MacroEnabled,
            )?),
            SessionFormat::Ods => Ok(crate::sheets::ods::export_ods(&self.workbook)?),
            SessionFormat::Delimited(delimiter) => {
                Ok(write_delimited(&self.workbook, DELIMITED_SHEET, delimiter).into_bytes())
            }
        }
    }

    #[must_use]
    pub fn is_unmodified(&self) -> bool {
        self.source.is_some()
    }

    #[must_use]
    pub fn is_signed(&self) -> bool {
        self.workbook.is_signed()
    }
}

impl Default for WorkbookSession {
    fn default() -> Self {
        Self::blank()
    }
}

pub fn render_sheet_png(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
) -> Result<Vec<u8>, SdkError> {
    render_sheet_png_with_report(workbook, sheet_index, geometry, viewport, dpi).map(|(png, _)| png)
}

pub fn render_sheet_png_with_report(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
) -> Result<(Vec<u8>, ImageReport), SdkError> {
    let freeze = workbook
        .sheets
        .get(sheet_index)
        .map(|sheet| Freeze {
            rows: sheet.view.frozen_rows,
            cols: sheet.view.frozen_cols,
        })
        .unwrap_or_default();

    let regions = panes(geometry, viewport, freeze);
    let cf_exprs = crate::sheets::eval::conditional::CfExpressionRules::new(workbook, sheet_index);
    let lists: Vec<DisplayList> = regions
        .iter()
        .map(|pane| {
            crate::sheets::layout::layout_viewport_with(
                workbook,
                sheet_index,
                geometry,
                &pane.viewport,
                &cf_exprs,
            )
        })
        .collect();
    let paints: Vec<PanePaint<'_>> = regions
        .iter()
        .zip(&lists)
        .map(|(pane, display_list)| PanePaint {
            pane: *pane,
            display_list,
        })
        .collect();

    let media = RetainedMedia::of(workbook);
    Ok(render_panes_png_with_images(
        &paints, geometry, viewport, dpi, &media,
    )?)
}

/// Render exactly the cells under `viewport`, with nothing pinned.
///
/// For a host whose grid is a set of these pictures and which holds the frozen
/// bands still itself. Cell text is set the way its style asks — aligned,
/// wrapped, turned, kept inside its cell or run into empty neighbours — and a
/// line that crosses from one tile into the next is drawn in both.
///
/// # Errors
///
/// As [`render_sheet_png`].
pub fn render_sheet_tile_png(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
) -> Result<Vec<u8>, SdkError> {
    let exprs = crate::sheets::eval::conditional::CfExpressionRules::new(workbook, sheet_index);
    let tile = layout_tile(workbook, sheet_index, geometry, viewport, &exprs);
    let gridlines = workbook
        .sheets
        .get(sheet_index)
        .is_none_or(|sheet| !sheet.view.hide_gridlines);
    let media = RetainedMedia::of(workbook);
    Ok(render_tile_png(
        &tile, gridlines, geometry, viewport, dpi, &media,
    )?)
}

pub fn sheet_pdf_with_context(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    title: &str,
    ctx: &PrintContext<'_>,
) -> Result<(Vec<u8>, CompatibilityReport), SdkError> {
    sheet_pdf_with_glyphs(workbook, sheet_index, geometry, title, ctx)
        .map(|(bytes, report, _)| (bytes, report))
}

fn sheet_pdf_with_glyphs(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    title: &str,
    ctx: &PrintContext<'_>,
) -> Result<(Vec<u8>, CompatibilityReport, GlyphReport), SdkError> {
    let meta = PdfMetadata {
        title: title.to_owned(),
    };
    let Some(plan) =
        crate::sheets::layout::print::paginate_with_context(workbook, sheet_index, geometry, ctx)
    else {
        let (bytes, _) = write_pdf(&[], geometry, &meta)?;
        return Ok((
            bytes,
            CompatibilityReport::default(),
            GlyphReport::default(),
        ));
    };

    struct BandSpec {
        list: usize,
        rows: (u32, u32),
        cols: (u32, u32),
        origin: (i64, i64),
    }
    let title_rows = plan.scope.title_rows.filter(|_| plan.title_height > 0);
    let title_cols = plan.scope.title_cols.filter(|_| plan.title_width > 0);
    let mut page_specs: Vec<Vec<BandSpec>> = Vec::with_capacity(plan.pages.len());
    for page in &plan.pages {
        let mut specs = Vec::new();
        if let (Some(rows), Some(cols)) = (title_rows, title_cols) {
            specs.push(BandSpec {
                list: 0,
                rows,
                cols,
                origin: (0, 0),
            });
        }
        if let Some(rows) = title_rows {
            specs.push(BandSpec {
                list: 0,
                rows,
                cols: page.cols,
                origin: (plan.title_width, 0),
            });
        }
        if let Some(cols) = title_cols {
            specs.push(BandSpec {
                list: 0,
                rows: page.rows,
                cols,
                origin: (0, plan.title_height),
            });
        }
        specs.push(BandSpec {
            list: 0,
            rows: page.rows,
            cols: page.cols,
            origin: (plan.title_width, plan.title_height),
        });
        page_specs.push(specs);
    }

    let cf_exprs = crate::sheets::eval::conditional::CfExpressionRules::new(workbook, sheet_index);
    type BandKey = ((u32, u32), (u32, u32));
    let mut cache: BTreeMap<BandKey, usize> = BTreeMap::new();
    let mut lists: Vec<DisplayList> = Vec::new();
    for specs in &mut page_specs {
        for spec in specs.iter_mut() {
            let key = (spec.rows, spec.cols);
            spec.list = *cache.entry(key).or_insert_with(|| {
                lists.push(crate::sheets::layout::layout_range(
                    workbook,
                    sheet_index,
                    geometry,
                    crate::sheets::layout::VisibleRange {
                        rows: spec.rows,
                        cols: spec.cols,
                    },
                    &cf_exprs,
                ));
                lists.len() - 1
            });
        }
    }

    let (width, height) = if plan.landscape {
        (plan.paper.height, plan.paper.width)
    } else {
        (plan.paper.width, plan.paper.height)
    };
    let (furniture_left, furniture_width) = if plan.header_footers.align_with_margins {
        (
            plan.margins[3],
            (width - plan.margins[3] - plan.margins[1]).max(0),
        )
    } else {
        (0, width)
    };
    let furniture_scale = if plan.header_footers.scale_with_doc {
        plan.scale
    } else {
        1.0
    };
    let total_pages = plan.pages.len();
    let pages: Vec<PdfPage<'_>> = page_specs
        .iter()
        .enumerate()
        .map(|(index, specs)| {
            let (header, footer) = plan.furniture(index);
            let number = plan.page_number(index);
            PdfPage {
                width,
                height,
                margin_left: plan.margins[3],
                margin_top: plan.margins[0],
                scale: plan.scale,
                bands: specs
                    .iter()
                    .map(|spec| PdfBand {
                        display_list: &lists[spec.list],
                        rows: spec.rows,
                        cols: spec.cols,
                        origin: spec.origin,
                        gridlines: plan.gridlines,
                    })
                    .collect(),
                header: PdfFurniture {
                    sections: header.resolve(number, total_pages),
                    left: furniture_left,
                    width: furniture_width,
                    inset: plan.header_footers.header_margin,
                    scale: furniture_scale,
                },
                footer: PdfFurniture {
                    sections: footer.resolve(number, total_pages),
                    left: furniture_left,
                    width: furniture_width,
                    inset: plan.header_footers.footer_margin,
                    scale: furniture_scale,
                },
            }
        })
        .collect();

    let (bytes, images) = write_pdf(&pages, geometry, &meta)?;
    let mut report = image_loss(&images);
    if plan.scope.extra_areas > 0 {
        report.record_n(
            "print area (only the first rectangle)",
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
            u64::from(plan.scope.extra_areas),
        );
    }
    if plan.truncated {
        report.record(
            "printed pages (over the page cap)",
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
    }
    for (code, count) in &plan.header_footers.refused {
        report.record_n(
            code,
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
            *count,
        );
    }
    let glyphs = images.glyphs;
    let mut by_script: BTreeMap<&'static str, Vec<char>> = BTreeMap::new();
    for &ch in &glyphs.undrawn {
        by_script
            .entry(crate::sheets::render::script_of(ch))
            .or_default()
            .push(ch);
    }
    for (script, chars) in &by_script {
        let sample: String = chars.iter().take(8).collect();
        report.record_n(
            &format!("text in {script} (no installed face covers it: {sample})"),
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
            chars.len() as u64,
        );
    }
    let unlisted = glyphs.undrawn_total.saturating_sub(glyphs.undrawn.len());
    if unlisted > 0 {
        report.record_n(
            "text in further characters (no installed face covers them)",
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
            unlisted as u64,
        );
    }
    Ok((bytes, report, glyphs))
}

#[derive(Debug, Default)]
struct RetainedMedia<'a> {
    parts: BTreeMap<&'a str, &'a [u8]>,
}

impl<'a> RetainedMedia<'a> {
    fn of(workbook: &'a Workbook) -> Self {
        Self {
            parts: workbook
                .retained_parts
                .iter()
                .map(|part| (part.path.as_str(), part.bytes.as_slice()))
                .collect(),
        }
    }
}

impl ImageSource for RetainedMedia<'_> {
    fn part_bytes(&self, path: &str) -> Option<&[u8]> {
        self.parts.get(path).copied()
    }
}

#[must_use]
pub fn image_loss(images: &ImageReport) -> CompatibilityReport {
    let mut report = CompatibilityReport::default();
    for undrawn in &images.undrawn {
        report.record(
            undrawn.reason.feature(),
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
    }
    report
}

enum RecalcPlan {
    Skip,
    Cells(Vec<(usize, CellRef)>),
    Full,
}

fn recalc_plan(op: &Operation) -> RecalcPlan {
    match op {
        Operation::SetCell { sheet, at, .. }
        | Operation::SetValue { sheet, at, .. }
        | Operation::ClearCell { sheet, at } => RecalcPlan::Cells(vec![(*sheet, *at)]),
        Operation::SetStyle { .. }
        | Operation::SetColumnWidth { .. }
        | Operation::SetRowHeight { .. }
        | Operation::SetTabColor { .. } => RecalcPlan::Skip,
        Operation::SetMacros(_) => RecalcPlan::Skip,
        Operation::SetSheetMetadata { changed, .. } => {
            if changed.intersects(SheetFields::HIDDEN_ROWS.union(SheetFields::FILTER_HIDDEN)) {
                RecalcPlan::Full
            } else {
                RecalcPlan::Skip
            }
        }
        Operation::MoveSheet { .. } => RecalcPlan::Full,
        Operation::MoveColumns { .. }
        | Operation::MoveRows { .. }
        | Operation::MoveRange { .. }
        | Operation::ShiftCells { .. }
        | Operation::InsertRows { .. }
        | Operation::DeleteRows { .. }
        | Operation::InsertColumns { .. }
        | Operation::DeleteColumns { .. }
        | Operation::InsertSheet { .. }
        | Operation::RemoveSheet { .. }
        | Operation::RenameSheet { .. }
        | Operation::SetDefinedNames(_) => RecalcPlan::Full,
        Operation::Batch(ops) => {
            let mut cells = Vec::new();
            for o in ops {
                match recalc_plan(o) {
                    RecalcPlan::Full => return RecalcPlan::Full,
                    RecalcPlan::Cells(mut c) => cells.append(&mut c),
                    RecalcPlan::Skip => {}
                }
            }
            if cells.is_empty() {
                RecalcPlan::Skip
            } else {
                RecalcPlan::Cells(cells)
            }
        }
    }
}

pub mod autofilter;
pub mod views;

enum Typed<'i> {
    Clear,
    Quoted(&'i str),
    Formula(crate::sheets::formula::Expr),
    Entry(entry::Entry),
    Iso(f64, &'static str),
    Number(f64),
    Text,
}
mod what_if;

pub use crate::sheets::eval::goal_seek::{GoalSeekOptions, GoalSeekResult};
pub use what_if::GoalSeekError;

use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::sdk::views::PersonalViews;

#[cfg(test)]
mod custom_function_tests;
#[cfg(test)]
mod tests;

fn delimited_loss(workbook: &Workbook, sheet_index: usize) -> CompatibilityReport {
    let mut report = CompatibilityReport::default();
    let mut gone = |feature: &str, count: usize| {
        report.record_n(
            feature,
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
            count as u64,
        );
    };

    gone("other sheets", workbook.sheets.len().saturating_sub(1));
    gone("defined names", workbook.defined_names.len());
    gone(
        "macros",
        workbook.macros.macros.len() + workbook.macros.custom_functions.len(),
    );

    let Some(sheet) = workbook.sheets.get(sheet_index) else {
        return report;
    };

    let mut formulas = 0usize;
    let mut formatted = 0usize;
    for (_, cell) in sheet.cells.iter() {
        if cell.formula.is_some() {
            formulas += 1;
        }
        if cell
            .style
            .and_then(|id| workbook.styles.get(id))
            .is_some_and(|style| !delimited_carries_style(style))
        {
            formatted += 1;
        }
    }
    gone("cell formatting", formatted);
    gone("merged cells", sheet.merges.len());
    gone("column widths", usize::from(!sheet.columns.is_empty()));
    gone("row heights", usize::from(!sheet.rows.is_empty()));
    gone("hidden rows", sheet.hidden_rows.len());
    gone("hidden columns", sheet.hidden_cols.len());
    gone(
        "outline groups",
        sheet.row_outline_levels.len() + sheet.col_outline_levels.len(),
    );
    gone(
        "frozen panes",
        usize::from(sheet.view.frozen_rows > 0 || sheet.view.frozen_cols > 0),
    );
    let view_settings = crate::sheets::model::SheetView {
        frozen_rows: 0,
        frozen_cols: 0,
        tab_selected: false,
        ..sheet.view
    };
    gone(
        "sheet view settings",
        usize::from(view_settings != Default::default()),
    );
    gone("tab colour", usize::from(sheet.tab_color.is_some()));
    gone("data validation", sheet.validations.len());
    gone("conditional formatting", sheet.conditional_formats.len());
    gone("comments", sheet.comments.len());
    gone("hyperlinks", sheet.hyperlinks.len());
    gone(
        "print setup",
        usize::from(sheet.print != Default::default()),
    );
    gone("charts", sheet.charts.len());
    gone("images", sheet.images.len());
    gone("sort state", usize::from(sheet.sort_state.is_some()));
    gone("sheet format", sheet.format_pr.len());

    report.record_n(
        "formulas",
        ModelOutcome::Degraded,
        RetentionOutcome::NotRetained,
        formulas as u64,
    );
    report
}

fn delimited_carries_style(style: &Style) -> bool {
    let mut bare = style.clone();
    let format = bare.number_format.take();
    bare == Style::default() && format.is_none_or(|code| crate::sheets::io::is_date_format(&code))
}

fn apply_environment(workbook: &mut Workbook, config: &SessionConfig) {
    workbook.volatile_now = config.environment.now;
    workbook.volatile_seed = config.environment.seed;
}

fn custom_function_loss(workbook: &Workbook, report: &mut CompatibilityReport) {
    let mut names: Vec<String> = workbook.macros.declared_custom_function_names();
    for spec in workbook.custom.functions() {
        if !names.contains(&spec.name) {
            names.push(spec.name.clone());
        }
    }
    if names.is_empty() {
        return;
    }
    let mut counts = vec![0u64; names.len()];
    for sheet in &workbook.sheets {
        for (_, cell) in sheet.cells.iter() {
            let Some(expr) = cell.formula.and_then(|h| workbook.formula(h)) else {
                continue;
            };
            let mut called = Vec::new();
            function_names(expr, &mut called);
            for (i, name) in names.iter().enumerate() {
                if called.iter().any(|c| c == name) {
                    counts[i] += 1;
                }
            }
        }
    }
    for (name, count) in names.iter().zip(counts) {
        if count > 0 {
            report.record_n(
                &format!("custom function {name} (Excel shows #NAME?)"),
                ModelOutcome::Degraded,
                RetentionOutcome::Preserved,
                count,
            );
        }
    }
}

fn function_names(expr: &crate::sheets::formula::Expr, out: &mut Vec<String>) {
    use crate::sheets::formula::Expr;
    match expr {
        Expr::Function { name, args } => {
            out.push(name.clone());
            args.iter().for_each(|a| function_names(a, out));
        }
        Expr::Call { callee, args } => {
            function_names(callee, out);
            args.iter().for_each(|a| function_names(a, out));
        }
        Expr::Unary { operand, .. } => function_names(operand, out),
        Expr::Binary { left, right, .. } => {
            function_names(left, out);
            function_names(right, out);
        }
        _ => {}
    }
}

fn report_uncomputable(workbook: &Workbook, report: &mut CompatibilityReport) {
    let declared = workbook.macros.declared_custom_function_names();
    for sheet in &workbook.sheets {
        for (_, cell) in sheet.cells.iter() {
            if !cell
                .flags
                .contains(crate::sheets::model::CellFlags::FILE_CACHED)
            {
                continue;
            }
            let Some(expr) = cell.formula.and_then(|h| workbook.formula(h)) else {
                continue;
            };
            for name in crate::sheets::eval::cannot_compute(workbook, expr) {
                if name.starts_with('(') {
                    continue;
                }
                let shown = name
                    .strip_prefix("_xlfn._xlws.")
                    .or_else(|| name.strip_prefix("_xlfn."))
                    .unwrap_or(&name);
                let kind = if declared.iter().any(|d| d == shown) {
                    "custom-function"
                } else {
                    "unsupported"
                };
                report.record(
                    &format!("f/{kind}:{shown}"),
                    ModelOutcome::Degraded,
                    RetentionOutcome::Preserved,
                );
            }
        }
    }
}

fn file_calculation_mode(workbook: &Workbook) -> CalculationMode {
    workbook
        .settings
        .calc
        .get("calcMode")
        .map_or(CalculationMode::Automatic, |m| {
            CalculationMode::from_token(m)
        })
}

fn write_calculation_mode(workbook: &mut Workbook, mode: CalculationMode) {
    match mode {
        CalculationMode::Automatic => {
            workbook.settings.calc.remove("calcMode");
        }
        CalculationMode::Manual => {
            workbook
                .settings
                .calc
                .insert("calcMode".to_owned(), mode.token().to_owned());
        }
    }
}
