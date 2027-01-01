mod a1;
mod chart;
mod error;
mod pivot;
mod read;
mod report;
mod styles;
mod theme;
pub mod vba;

pub use error::{ImportError, Overrun};
pub use report::{CompatibilityEntry, CompatibilityReport, ModelOutcome, RetentionOutcome};
pub use theme::stock_theme_slots;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::sheets::formula::stored::{ABSOLUTE, Origin};
use crate::sheets::formula::{
    Expr, FormulaError, strip_bound_name_prefixes, strip_future_prefixes,
};

fn parse_formula(text: &str) -> Result<Expr, FormulaError> {
    let mut expr = crate::sheets::formula::parse(text)?;
    strip_future_prefixes(&mut expr);
    strip_bound_name_prefixes(&mut expr);
    Ok(expr)
}

fn read_core_properties(bytes: &[u8], into: &mut crate::sheets::model::DocumentProperties) {
    use crate::sheets::import::read::text_of;
    let mut reader = quick_xml::Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut field: Option<String> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) => {
                field = Some(String::from_utf8_lossy(e.name().as_ref()).into_owned());
            }
            Ok(quick_xml::events::Event::Text(e)) => {
                let Some(name) = field.as_deref() else {
                    continue;
                };
                let Ok(text) = text_of(&e) else { continue };
                match name.rsplit(':').next().unwrap_or(name) {
                    "title" => into.title = text,
                    "subject" => into.subject = text,
                    "description" => into.description = text,
                    "creator" => into.creator = text,
                    "lastModifiedBy" => into.last_modified_by = text,
                    "created" => into.created = text,
                    "modified" => into.modified = text,
                    "language" => into.language = text,
                    "keywords" => {
                        into.keywords = text
                            .split(',')
                            .map(str::trim)
                            .filter(|k| !k.is_empty())
                            .map(str::to_owned)
                            .collect();
                    }
                    _ => {}
                }
            }
            Ok(quick_xml::events::Event::End(_)) => field = None,
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
}
use crate::sheets::model::{
    AutoFilter, Cell, CellComment, CellRef, CellValue, CfRule, CommentReply, ConditionalFormat,
    CustomFilter, DataValidation, DefinedName, DvKind, DvOperator, ErrorValue, FilterOp,
    FilterRule, Id, IdGenerator, RetainedPart, RetainedRel, Sheet, SheetId, SheetVisibility,
    StringId, Workbook,
};
use crate::sheets::ooxml::{OoxmlLimits, SpreadsheetPackage};

use a1::{Parsed, parse_a1, parse_a1_classified, parse_range_classified};
use read::{
    RawCell, RawThreadedComment, parse_comments, parse_date1904, parse_defined_names,
    parse_persons, parse_retained_refs, parse_shared_strings, parse_table, parse_table_parts,
    parse_threaded_comments, parse_workbook_settings, parse_worksheet,
};
use styles::{StyleSheet, parse_styles};
use theme::{ThemePalette, parse_theme};

const WORKBOOK_NAMESPACE: u64 = 0x574b_0000_0000_0000;
const SHEET_NAMESPACE: u64 = 0x5348_0000_0000_0000;
const SHARED_STRINGS_PART: &str = "xl/sharedStrings.xml";
const STYLES_PART: &str = "xl/styles.xml";
const THEME_PART: &str = "xl/theme/theme1.xml";
const COMMENTS_REL_SUFFIX: &str = "/comments";
const THREADED_COMMENTS_REL_SUFFIX: &str = "/threadedComment";
const DRAWING_REL_SUFFIX: &str = "/drawing";
const CHART_REL_SUFFIX: &str = "/chart";
const IMAGE_REL_SUFFIX: &str = "/image";
const PERSONS_REL_SUFFIX: &str = "/person";
const MAX_SQREF_AREAS: usize = 1024;
const MAX_REPORT_PART_FEATURES: usize = 256;

fn note_out_of_grid<T>(report: &mut CompatibilityReport, feature: &str, parsed: &Parsed<T>) {
    if parsed.is_out_of_grid() {
        report.record(
            feature,
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
    }
}

fn cf_report_feature(kind: &str) -> &'static str {
    match kind {
        "cellIs" => "conditionalFormatting/cellIs",
        "expression" => "conditionalFormatting/expression",
        "iconSet" => "conditionalFormatting/iconSet",
        "timePeriod" => "conditionalFormatting/timePeriod",
        "beginsWith" => "conditionalFormatting/beginsWith",
        "endsWith" => "conditionalFormatting/endsWith",
        "containsText" => "conditionalFormatting/containsText",
        "notContainsText" => "conditionalFormatting/notContainsText",
        "containsBlanks" => "conditionalFormatting/containsBlanks",
        "notContainsBlanks" => "conditionalFormatting/notContainsBlanks",
        "containsErrors" => "conditionalFormatting/containsErrors",
        "notContainsErrors" => "conditionalFormatting/notContainsErrors",
        "colorScale" => "conditionalFormatting/colorScale",
        "dataBar" => "conditionalFormatting/dataBar",
        _ => "conditionalFormatting/unsupported",
    }
}

fn expr_within_grid(expr: &Expr, origin: Origin) -> bool {
    let within = |r: &crate::sheets::formula::stored::StoredRef| {
        r.resolve(origin).is_some_and(|at| {
            at.row <= crate::sheets::model::GRID_MAX_ROW
                && at.col <= crate::sheets::model::GRID_MAX_COL
        })
    };
    match expr {
        Expr::Reference(r) => within(r),
        Expr::Range(a, b) => within(a) && within(b),
        Expr::Reference3d(r) => within(&r.start) && r.end.as_ref().is_none_or(within),
        Expr::Unary { operand, .. } => expr_within_grid(operand, origin),
        Expr::Binary { left, right, .. } => {
            expr_within_grid(left, origin) && expr_within_grid(right, origin)
        }
        Expr::Function { args, .. } => args.iter().all(|a| expr_within_grid(a, origin)),
        Expr::Call { callee, args } => {
            expr_within_grid(callee, origin) && args.iter().all(|a| expr_within_grid(a, origin))
        }
        _ => true,
    }
}

fn carried_within_grid(attrs: &BTreeMap<String, String>) -> bool {
    attrs.iter().all(|(key, value)| match key.as_str() {
        "ref" | "sqref" | "activeCell" | "topLeftCell" => value
            .split_whitespace()
            .all(|area| !parse_range_classified(area).is_out_of_grid()),
        _ => true,
    })
}

#[derive(Debug)]
pub struct Import {
    pub workbook: Workbook,
    pub report: CompatibilityReport,
}

fn retain_unmodelled(
    package: &mut SpreadsheetPackage,
    workbook: &mut Workbook,
    sheet_parts: &[String],
    report: &mut CompatibilityReport,
) -> Result<(), ImportError> {
    let limits = *package.limits();
    let content_types = package.content_types()?;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let generated: BTreeSet<String> = sheet_parts.iter().cloned().collect();

    let workbook_part = package.workbook_part().to_owned();
    let mut queue: Vec<String> = std::iter::once(String::new())
        .chain(std::iter::once(workbook_part.clone()))
        .chain(sheet_parts.iter().cloned())
        .collect();
    while let Some(source) = queue.pop() {
        let kind = PartKind::of(&source, &workbook_part, sheet_parts);
        for rel in package.relationships_of(&source, &limits)? {
            if is_modelled(kind, &rel.rel_type) {
                continue;
            }
            if rel.external {
                workbook.retained_rels.push(RetainedRel {
                    source: source.clone(),
                    id: rel.id,
                    rel_type: rel.rel_type,
                    target: rel.target,
                    external: true,
                });
                continue;
            }
            let target = resolve_part(&source, &rel.target);
            if kind == PartKind::Workbook
                && workbook.macros.is_empty()
                && rel.rel_type == crate::sheets::model::JSA_PROJECT_REL_TYPE
                && package.contains(&target)
            {
                let bytes = package.read_part(&target)?;
                match crate::sheets::model::MacroLibrary::from_jsa_project(&bytes) {
                    Ok(library) => {
                        workbook.macros = library;
                        seen.insert(target);
                        continue;
                    }
                    Err(_) => report.record(
                        "macros (unreadable macros part, kept as is)",
                        ModelOutcome::Omitted,
                        RetentionOutcome::Preserved,
                    ),
                }
            }
            workbook.retained_rels.push(RetainedRel {
                source: source.clone(),
                id: rel.id,
                rel_type: rel.rel_type,
                target: rel.target,
                external: false,
            });
            if generated.contains(&target) || !seen.insert(target.clone()) {
                continue;
            }
            if !package.contains(&target) {
                if seen.len() <= MAX_REPORT_PART_FEATURES {
                    report.record(
                        &target,
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    );
                } else {
                    report.record(
                        "(overflow)",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    );
                }
                continue;
            }
            let bytes = package.read_part(&target)?;
            if target.eq_ignore_ascii_case("docProps/core.xml") {
                read_core_properties(&bytes, &mut workbook.properties);
            }
            workbook.retained_parts.push(RetainedPart {
                content_type: content_types.resolve(&target).map(str::to_owned),
                path: target.clone(),
                bytes,
            });
            queue.push(target);
        }
    }
    workbook.retained_parts.sort_by(|a, b| a.path.cmp(&b.path));
    workbook
        .retained_rels
        .sort_by(|a, b| (&a.source, &a.id).cmp(&(&b.source, &b.id)));
    workbook.retained_rels.dedup();
    Ok(())
}

const PIVOT_TABLE_REL_SUFFIX: &str = "/pivotTable";
const PIVOT_CACHE_REL_SUFFIX: &str = "/pivotCacheDefinition";

fn read_pivots(
    package: &mut SpreadsheetPackage,
    workbook: &mut Workbook,
    report: &mut CompatibilityReport,
) -> Result<(), ImportError> {
    let limits = *package.limits();
    let sheet_parts: Vec<String> = package.sheets().iter().map(|s| s.part.clone()).collect();
    let mut next_id = 1u32;

    for (index, part) in sheet_parts.iter().enumerate() {
        let rels: Vec<_> = package
            .relationships_of(part, &limits)?
            .into_iter()
            .filter(|r| !r.external && r.rel_type.ends_with(PIVOT_TABLE_REL_SUFFIX))
            .collect();
        for rel in rels {
            let target = resolve_part(part, &rel.target);
            if !package.contains(&target) {
                continue;
            }
            let spec = pivot::parse_pivot_table(&package.read_part(&target)?)?;
            let cache = match package.related_part(&target, PIVOT_CACHE_REL_SUFFIX, &limits)? {
                Some(cache_part) if package.contains(&cache_part) => {
                    pivot::parse_pivot_cache(&package.read_part(&cache_part)?)?
                }
                _ => {
                    report.record(
                        "pivotTable",
                        ModelOutcome::Degraded,
                        RetentionOutcome::Preserved,
                    );
                    continue;
                }
            };

            let Some((source_sheet, source)) = resolve_pivot_source(workbook, &cache) else {
                report.record(
                    "pivotTable",
                    ModelOutcome::Degraded,
                    RetentionOutcome::Preserved,
                );
                continue;
            };
            let (model, losses) =
                pivot::to_model(&spec, &cache, next_id, source_sheet, source, target);
            workbook.sheets[index].pivots.push(model);
            next_id += 1;
            report.record_n(
                "pivotTable/calculatedField",
                ModelOutcome::Omitted,
                RetentionOutcome::Preserved,
                losses.calculated_fields,
            );
            report.record_n(
                "pivotTable/groupField",
                ModelOutcome::Omitted,
                RetentionOutcome::Preserved,
                losses.group_fields,
            );
            report.record_n(
                "pivotTable/showDataAs",
                ModelOutcome::Degraded,
                RetentionOutcome::Preserved,
                losses.shown_as,
            );
            report.record(
                "pivotTable",
                if losses.any() {
                    ModelOutcome::Degraded
                } else {
                    ModelOutcome::Mapped
                },
                RetentionOutcome::Preserved,
            );
        }
    }
    Ok(())
}

fn resolve_pivot_source(
    workbook: &Workbook,
    cache: &pivot::CacheSpec,
) -> Option<(
    crate::sheets::model::SheetId,
    crate::sheets::model::CellRange,
)> {
    if let Some(name) = &cache.name {
        for sheet in &workbook.sheets {
            if let Some(table) = sheet.tables.iter().find(|t| &t.name == name) {
                let mut range = table.range;
                range.end.row = range.end.row.saturating_sub(table.totals_row_count);
                return Some((sheet.id, range));
            }
        }
    }
    let range = cache.range?;
    let sheet_name = cache.sheet.as_deref()?;
    let sheet = workbook.sheets.iter().find(|s| s.name == sheet_name)?;
    Some((sheet.id, range))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PartKind {
    Root,
    Workbook,
    Worksheet,
    Other,
}

impl PartKind {
    fn of(source: &str, workbook_part: &str, sheet_parts: &[String]) -> Self {
        if source.is_empty() {
            Self::Root
        } else if source == workbook_part {
            Self::Workbook
        } else if sheet_parts.iter().any(|p| p == source) {
            Self::Worksheet
        } else {
            Self::Other
        }
    }
}

fn is_modelled(kind: PartKind, rel_type: &str) -> bool {
    let modelled: &[&str] = match kind {
        PartKind::Root => &["/officeDocument"],
        PartKind::Workbook => &[
            "/worksheet",
            "/sharedStrings",
            "/styles",
            "/theme",
            "/calcChain",
            PERSONS_REL_SUFFIX,
        ],
        PartKind::Worksheet => &[
            "/vmlDrawing",
            "/hyperlink",
            "/table",
            COMMENTS_REL_SUFFIX,
            THREADED_COMMENTS_REL_SUFFIX,
        ],
        PartKind::Other => &[],
    };
    modelled.iter().any(|s| rel_type.ends_with(s))
}

#[allow(clippy::type_complexity)]
fn read_sheet_drawings(
    package: &mut SpreadsheetPackage,
    sheet_part: &str,
    report: &mut CompatibilityReport,
) -> Result<
    (
        Vec<crate::sheets::model::ChartView>,
        Vec<crate::sheets::model::ImageView>,
    ),
    ImportError,
> {
    let limits = *package.limits();
    let Some(drawing_part) = package
        .related_part(sheet_part, DRAWING_REL_SUFFIX, &limits)?
        .filter(|p| package.contains(p))
    else {
        return Ok((Vec::new(), Vec::new()));
    };
    let drawing_xml = package.read_part(&drawing_part)?;
    let anchors = chart::parse_drawing(&drawing_xml)?;
    if anchors.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let rels = package.relationships_of(&drawing_part, &limits)?;

    let mut charts = Vec::new();
    let mut images = Vec::new();
    for anchor in anchors {
        let Some(rel_id) = anchor.rel_id else {
            continue;
        };
        let Some(rel) = rels.iter().find(|r| r.id == rel_id) else {
            continue;
        };
        if rel.external {
            continue;
        }
        let target = resolve_part(&drawing_part, &rel.target);
        if !package.contains(&target) {
            continue;
        }
        if rel.rel_type.ends_with(CHART_REL_SUFFIX) {
            let spec = chart::parse_chart(&package.read_part(&target)?)?;
            let kind = spec
                .kind
                .unwrap_or(crate::sheets::model::ChartKind::Unsupported);
            if kind == crate::sheets::model::ChartKind::Unsupported {
                report.record(
                    chart::ChartGap::Type.feature(),
                    ModelOutcome::Omitted,
                    RetentionOutcome::Preserved,
                );
            }
            for gap in &spec.gaps {
                report.record(
                    gap.feature(),
                    ModelOutcome::Degraded,
                    RetentionOutcome::Preserved,
                );
            }
            charts.push(crate::sheets::model::ChartView {
                id: 0,
                anchor: anchor.range,
                from_offset: anchor.from_offset,
                to_offset: anchor.to_offset,
                kind,
                grouping: spec.grouping,
                title: spec.title,
                series: spec.series,
                legend: spec.legend,
                x_title: spec.x_title,
                y_title: spec.y_title,
                part: Some(target),
            });
        } else if rel.rel_type.ends_with(IMAGE_REL_SUFFIX) {
            images.push(crate::sheets::model::ImageView {
                anchor: anchor.range,
                from_offset: anchor.from_offset,
                to_offset: anchor.to_offset,
                extent: anchor.extent,
                part: target,
            });
        }
    }
    Ok((charts, images))
}

fn resolve_part(source: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_owned();
    }
    let dir = source.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for segment in target.split('/') {
        match segment {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn merge_threaded_comments(
    sheet: &mut Sheet,
    raw: Vec<RawThreadedComment>,
    persons: &BTreeMap<String, String>,
) {
    let author_of = |person_id: &Option<String>| -> Option<String> {
        person_id
            .as_ref()
            .and_then(|id| persons.get(id))
            .filter(|name| !name.is_empty())
            .cloned()
    };

    let (roots, replies): (Vec<_>, Vec<_>) = raw.into_iter().partition(|c| c.parent_id.is_none());

    let mut index_of: HashMap<String, usize> = HashMap::new();
    for root in roots {
        let Some(at) = parse_a1(&root.reference) else {
            continue;
        };
        let thread = CellComment {
            at,
            text: root.text,
            author: author_of(&root.person_id),
            created: root.date,
            resolved: root.done,
            replies: Vec::new(),
        };
        match sheet
            .comments
            .iter()
            .position(|c| c.at.row == at.row && c.at.col == at.col)
        {
            Some(i) => {
                sheet.comments[i] = thread;
                index_of.insert(root.id, i);
            }
            None => {
                index_of.insert(root.id, sheet.comments.len());
                sheet.comments.push(thread);
            }
        }
    }

    for reply in replies {
        let Some(&i) = reply.parent_id.as_ref().and_then(|p| index_of.get(p)) else {
            continue;
        };
        sheet.comments[i].replies.push(CommentReply {
            text: reply.text,
            author: author_of(&reply.person_id),
            created: reply.date,
        });
    }
}

struct Budget {
    limits: crate::sheets::ooxml::SpreadsheetLimits,
    cells: usize,
    merges: usize,
}

impl Budget {
    fn new(limits: crate::sheets::ooxml::SpreadsheetLimits) -> Self {
        Self {
            limits,
            cells: 0,
            merges: 0,
        }
    }

    fn cell(&mut self) -> Result<(), ImportError> {
        self.cells += 1;
        if self.cells > self.limits.max_populated_cells {
            return Err(ImportError::OverBudget {
                what: crate::sheets::import::Overrun::PopulatedCells,
                limit: self.limits.max_populated_cells,
            });
        }
        Ok(())
    }

    fn merge(&mut self) -> Result<(), ImportError> {
        self.merges += 1;
        if self.merges > self.limits.max_merged_ranges {
            return Err(ImportError::OverBudget {
                what: crate::sheets::import::Overrun::MergedRanges,
                limit: self.limits.max_merged_ranges,
            });
        }
        Ok(())
    }

    fn shared_strings(&self, count: usize) -> Result<(), ImportError> {
        if count > self.limits.max_shared_strings {
            return Err(ImportError::OverBudget {
                what: crate::sheets::import::Overrun::SharedStrings,
                limit: self.limits.max_shared_strings,
            });
        }
        Ok(())
    }

    fn defined_names(&self, count: usize) -> Result<(), ImportError> {
        if count > self.limits.max_defined_names {
            return Err(ImportError::OverBudget {
                what: crate::sheets::import::Overrun::DefinedNames,
                limit: self.limits.max_defined_names,
            });
        }
        Ok(())
    }
}

pub fn import_package(bytes: Vec<u8>) -> Result<Import, ImportError> {
    import_package_with(bytes, OoxmlLimits::default())
}

pub fn import_package_with(bytes: Vec<u8>, limits: OoxmlLimits) -> Result<Import, ImportError> {
    import_package_cancellable(bytes, limits, &crate::sheets::model::Never)
}

pub fn import_package_cancellable(
    bytes: Vec<u8>,
    limits: OoxmlLimits,
    cancel: &dyn crate::sheets::model::Cancel,
) -> Result<Import, ImportError> {
    let mut package = SpreadsheetPackage::open(bytes, limits)?;
    let mut report = CompatibilityReport::default();
    let mut workbook = Workbook::new(Id::from_parts(WORKBOOK_NAMESPACE, 1));
    let mut budget = Budget::new(limits.spreadsheet);

    let mut shared_ids: Vec<StringId> = Vec::new();
    if package.contains(SHARED_STRINGS_PART) {
        let xml = package.read_part(SHARED_STRINGS_PART)?;
        let values = parse_shared_strings(&xml)?;
        budget.shared_strings(values.len())?;
        for value in values {
            shared_ids.push(workbook.intern_rich_text(value));
        }
    }

    let palette = if package.contains(THEME_PART) {
        let xml = package.read_part(THEME_PART)?;
        parse_theme(&xml)?
    } else {
        ThemePalette::default()
    };
    let stylesheet = if package.contains(STYLES_PART) {
        let xml = package.read_part(STYLES_PART)?;
        parse_styles(&xml, &palette)?
    } else {
        StyleSheet::default()
    };
    workbook.theme_colors = palette.slots().to_vec();
    workbook.default_font_name = stylesheet.default_font_name.clone();
    workbook.default_font_size_hp = stylesheet.default_font_size_hp;
    workbook.cell_styles = stylesheet.cell_styles.clone();
    let xf_style_ids: Vec<Option<_>> = stylesheet
        .xf_styles
        .iter()
        .enumerate()
        .map(|(i, style)| {
            let mut style = style.clone();
            style.style_ref = stylesheet
                .xf_style_refs
                .get(i)
                .copied()
                .flatten()
                .filter(|id| *id != 0);
            if style.is_default() {
                None
            } else {
                Some(workbook.intern_style(style))
            }
        })
        .collect();

    let sheet_meta: Vec<(String, String, String)> = package
        .sheets()
        .iter()
        .map(|s| (s.name.clone(), s.part.clone(), s.state.clone()))
        .collect();

    let workbook_part_name = package.workbook_part().to_owned();
    let limits = *package.limits();
    let persons: BTreeMap<String, String> = match package
        .related_part(&workbook_part_name, PERSONS_REL_SUFFIX, &limits)?
        .filter(|p| package.contains(p))
    {
        Some(part) => {
            let pxml = package.read_part(&part)?;
            parse_persons(&pxml)?.into_iter().collect()
        }
        None => BTreeMap::new(),
    };

    let mut sheet_ids = IdGenerator::new(SHEET_NAMESPACE);
    let mut sheet_ids_by_index: Vec<SheetId> = Vec::new();
    for (name, part, state) in sheet_meta {
        let xml = package.read_part(&part)?;
        let worksheet = parse_worksheet(&xml, &palette)?;
        let sheet_id = SheetId(sheet_ids.next_id());
        sheet_ids_by_index.push(sheet_id);
        let mut sheet = Sheet::new(sheet_id, name);
        sheet.visibility = SheetVisibility::from_ooxml(&state);
        sheet.print = worksheet.print.clone();
        sheet.sort_state = worksheet.sort_state.clone();
        sheet.carried = worksheet
            .carried
            .iter()
            .filter(|(name, attrs)| {
                let ok = carried_within_grid(attrs);
                if !ok {
                    report.record(
                        &format!("{name}/outOfGrid"),
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    );
                }
                ok
            })
            .cloned()
            .collect();
        if let Some(ext) = &worksheet.ext_lst {
            sheet.ext_lst = Some(ext.clone());
            report.record("extLst", ModelOutcome::Omitted, RetentionOutcome::Preserved);
        }
        if worksheet.ext_lst_unreadable {
            report.record(
                "extLst/notUtf8",
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }
        sheet.format_pr = worksheet.format_pr.clone();
        sheet.view.right_to_left = worksheet.right_to_left;
        sheet.view.show_formulas = worksheet.show_formulas;
        sheet.view.hide_zeros = worksheet.hide_zeros;
        sheet.view.tab_selected = worksheet.tab_selected;
        sheet.retained_refs = worksheet.retained_refs.clone();
        sheet.protection = worksheet
            .protection
            .clone()
            .map(|attrs| crate::sheets::model::SheetProtection { attrs });

        let mut shared_masters: HashMap<u32, (CellRef, Expr)> = HashMap::new();
        for raw in &worksheet.cells {
            let (Some(si), Some(text)) = (raw.shared_index, raw.formula.as_deref()) else {
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            if let Some(at) = parse_a1(&raw.reference)
                && let Ok(expr) = parse_formula(text)
            {
                shared_masters.entry(si).or_insert((at, expr));
            }
        }

        for raw in worksheet.cells {
            let parsed = parse_a1_classified(&raw.reference);
            let Some(cell_ref) = parsed.ok() else {
                report.record(
                    if parsed.is_out_of_grid() {
                        "cellRef/outOfGrid"
                    } else {
                        "cellRef"
                    },
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained,
                );
                continue;
            };
            let value = map_value(&raw, &shared_ids, &mut workbook, &mut report);
            let mut cell = Cell::value(value);
            if let Some(index) = raw.style_index
                && let Some(Some(style_id)) = xf_style_ids.get(index as usize)
            {
                cell.style = Some(*style_id);
            }
            match raw.formula.as_deref() {
                Some(text) if !text.trim().is_empty() => match parse_formula(text) {
                    Ok(expr) if !expr_within_grid(&expr, ABSOLUTE) => {
                        report.record(
                            "f/outOfGrid",
                            ModelOutcome::Omitted,
                            RetentionOutcome::NotRetained,
                        );
                    }
                    Ok(expr) => {
                        cell.formula = Some(
                            workbook.store_formula_at(expr, Origin::at(cell_ref.row, cell_ref.col)),
                        );
                        report.record("f", ModelOutcome::Mapped, RetentionOutcome::NotApplicable);
                    }
                    Err(_) => {
                        cell.formula = Some(workbook.store_formula(Expr::Raw(text.to_owned())));
                        report.record(
                            "f/unparsed",
                            ModelOutcome::Degraded,
                            RetentionOutcome::Preserved,
                        );
                    }
                },
                Some(_) => {
                    let rebuilt = raw.shared_index.and_then(|si| shared_masters.get(&si)).map(
                        |(at, expr)| {
                            crate::sheets::formula::restore_at(
                                expr,
                                ABSOLUTE,
                                Origin::at(at.row, at.col),
                            )
                        },
                    );
                    let had_master = rebuilt.is_some();
                    match rebuilt
                        .filter(|e| expr_within_grid(e, Origin::at(cell_ref.row, cell_ref.col)))
                    {
                        Some(expr) => {
                            cell.formula = Some(workbook.store_formula(expr));
                            report.record(
                                "f",
                                ModelOutcome::Mapped,
                                RetentionOutcome::NotApplicable,
                            );
                        }
                        None if !had_master => {
                            report.record(
                                "f/sharedFollowerOfUnparsed",
                                ModelOutcome::Degraded,
                                RetentionOutcome::NotRetained,
                            );
                        }
                        None => {
                            report.record(
                                "f/outOfGrid",
                                ModelOutcome::Degraded,
                                RetentionOutcome::NotRetained,
                            );
                        }
                    }
                }
                None => {}
            }
            if cell.formula.is_some() && !cell.value.is_empty() {
                cell.flags
                    .insert(crate::sheets::model::CellFlags::FILE_CACHED);
            }
            if !cell.is_blank() {
                budget.cell()?;
                if crate::sheets::model::should_check(budget.cells) && cancel.cancelled() {
                    return Err(ImportError::Cancelled);
                }
                sheet.cells.set(cell_ref, cell);
            }
        }

        for reference in &worksheet.merges {
            match parse_range_classified(reference) {
                Parsed::Ok(range) => {
                    budget.merge()?;
                    sheet.merges.push(range);
                }
                Parsed::OutOfGrid => report.record(
                    "mergeCell/outOfGrid",
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained,
                ),
                Parsed::Malformed => report.record(
                    "mergeCell",
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained,
                ),
            }
        }
        for _ in 0..worksheet.out_of_grid_cols {
            report.record(
                "col/outOfGrid",
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }
        for _ in 0..worksheet.out_of_grid_rows {
            report.record(
                "row/outOfGrid",
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }
        if let Some((frozen_rows, frozen_cols)) = worksheet.frozen {
            sheet.view.frozen_rows = frozen_rows;
            sheet.view.frozen_cols = frozen_cols;
        }
        if let Some(zoom) = worksheet.zoom {
            sheet.view.zoom = zoom;
        }
        sheet.view.hide_gridlines = worksheet.hide_gridlines;
        sheet.view.hide_headers = worksheet.hide_headers;
        sheet.columns.default = worksheet.col_default;
        sheet.columns.sizes = worksheet.col_sizes;
        sheet.rows.default = worksheet.row_default;
        sheet.rows.sizes = worksheet.row_sizes;
        sheet.hidden_rows = worksheet.hidden_rows;
        sheet.hidden_cols = worksheet.hidden_cols;
        sheet.row_outline_levels = worksheet.row_outline_levels;
        sheet.col_outline_levels = worksheet.col_outline_levels;
        sheet.collapsed_rows = worksheet.collapsed_rows;
        sheet.collapsed_cols = worksheet.collapsed_cols;
        if let Some(outline) = worksheet.outline {
            sheet.outline = outline;
        }
        sheet.tab_color = worksheet.tab_color;

        if let Some(reference) = worksheet.auto_filter.as_deref() {
            note_out_of_grid(
                &mut report,
                "autoFilter/outOfGrid",
                &parse_range_classified(reference),
            );
            sheet.auto_filter = build_auto_filter(reference, worksheet.filter_columns);
        }

        for raw in worksheet.validations {
            let kind = DvKind::from_ooxml(&raw.kind);
            let trimmed = raw.formula1.trim();
            let values: Vec<String> = if kind == DvKind::List
                && trimmed.len() >= 2
                && trimmed.starts_with('"')
                && trimmed.ends_with('"')
            {
                trimmed[1..trimmed.len() - 1]
                    .split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            } else {
                Vec::new()
            };
            if kind == DvKind::None && values.is_empty() && raw.formula1.trim().is_empty() {
                continue;
            }
            for area in raw.sqref.split_whitespace().take(MAX_SQREF_AREAS) {
                let parsed = parse_range_classified(area);
                note_out_of_grid(&mut report, "dataValidation/outOfGrid", &parsed);
                if let Some(range) = parsed.ok() {
                    sheet.validations.push(DataValidation {
                        values: values.clone(),
                        kind,
                        operator: DvOperator::from_ooxml(&raw.operator),
                        formula1: raw.formula1.clone(),
                        formula2: raw.formula2.clone(),
                        allow_blank: raw.allow_blank,
                        error_style: raw.error_style.clone(),
                        hide_dropdown: raw.hide_dropdown,
                        ime_mode: raw.ime_mode.clone(),
                        error_title: raw.error_title.clone(),
                        error_text: raw.error_text.clone(),
                        prompt_title: raw.prompt_title.clone(),
                        prompt_text: raw.prompt_text.clone(),
                        ..DataValidation::none(range)
                    });
                }
            }
            let sqref = raw.sqref;
            if sqref.split_whitespace().count() > MAX_SQREF_AREAS {
                report.record(
                    "dataValidation/sqref",
                    ModelOutcome::Degraded,
                    RetentionOutcome::NotRetained,
                );
            }
        }

        for raw in worksheet.conditional_formats {
            let num = |i: usize| {
                raw.formulas
                    .get(i)
                    .and_then(|s| s.trim().parse::<f64>().ok())
            };
            let rule = match (raw.kind.as_str(), raw.operator.as_str()) {
                ("cellIs", "greaterThan") => num(0).map(CfRule::GreaterThan),
                ("cellIs", "lessThan") => num(0).map(CfRule::LessThan),
                ("cellIs", "equal") => num(0).map(CfRule::EqualTo),
                ("cellIs", "between") => match (num(0), num(1)) {
                    (Some(a), Some(b)) => Some(CfRule::Between(a, b)),
                    _ => None,
                },
                ("cellIs", "greaterThanOrEqual") => num(0).map(CfRule::GreaterThanOrEqual),
                ("cellIs", "lessThanOrEqual") => num(0).map(CfRule::LessThanOrEqual),
                ("cellIs", "notEqual") => num(0).map(CfRule::NotEqualTo),
                ("cellIs", "notBetween") => match (num(0), num(1)) {
                    (Some(a), Some(b)) => Some(CfRule::NotBetween(a, b)),
                    _ => None,
                },
                ("containsText", _) => raw.text.clone().map(CfRule::TextContains),
                ("colorScale", _) if raw.colors.len() >= 2 => {
                    Some(CfRule::ColorScale(raw.colors.clone()))
                }
                ("dataBar", _) => raw.colors.first().cloned().map(CfRule::DataBar),
                ("top10", _) => Some(CfRule::Top10 {
                    rank: raw.rank.max(1),
                    bottom: raw.bottom,
                    percent: raw.percent,
                }),
                ("aboveAverage", _) => Some(CfRule::AboveAverage {
                    below: !raw.above_average,
                    equal: raw.equal_average,
                }),
                ("duplicateValues", _) => Some(CfRule::DuplicateValues { unique: false }),
                ("uniqueValues", _) => Some(CfRule::DuplicateValues { unique: true }),
                ("expression", _) => raw
                    .formulas
                    .first()
                    .map(|f| f.trim())
                    .filter(|f| !f.is_empty())
                    .map(|f| CfRule::Expression(f.to_owned())),
                ("timePeriod", _) => raw
                    .formulas
                    .first()
                    .map(|f| f.trim())
                    .filter(|f| !f.is_empty())
                    .map(|f| CfRule::Expression(f.to_owned())),
                _ => None,
            };
            if raw.kind == "timePeriod" && rule.is_some() {
                report.record(
                    cf_report_feature("timePeriod"),
                    ModelOutcome::Degraded,
                    RetentionOutcome::NotRetained,
                );
            }
            let Some(rule) = rule else {
                report.record(
                    cf_report_feature(raw.kind.as_str()),
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained,
                );
                continue;
            };
            let scale_or_bar = matches!(raw.kind.as_str(), "colorScale" | "dataBar");
            let dxf = raw
                .dxf_id
                .and_then(|id| stylesheet.dxf_formats.get(id))
                .cloned()
                .unwrap_or_default();
            let fill = match dxf.fill.clone() {
                Some(f) => f,
                None if scale_or_bar || dxf.font_color.is_some() || dxf.bold => String::new(),
                None => {
                    report.record(
                        "conditionalFormatting/dxf",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    );
                    continue;
                }
            };
            for area in raw.sqref.split_whitespace().take(MAX_SQREF_AREAS) {
                let parsed = parse_range_classified(area);
                note_out_of_grid(&mut report, "conditionalFormatting/outOfGrid", &parsed);
                let Some(range) = parsed.ok() else {
                    continue;
                };
                sheet.conditional_formats.push(ConditionalFormat {
                    range,
                    rule: rule.clone(),
                    fill: fill.clone(),
                    font_color: dxf.font_color.clone(),
                    bold: dxf.bold,
                    priority: raw.priority,
                    stop_if_true: raw.stop_if_true,
                });
            }
        }

        let comments_part = package
            .related_part(&part, COMMENTS_REL_SUFFIX, &limits)?
            .filter(|p| package.contains(p));
        if let Some(comments_part) = comments_part {
            let cxml = package.read_part(&comments_part)?;
            for (reference, author, text) in parse_comments(&cxml)? {
                if text.is_empty() {
                    continue;
                }
                let parsed = parse_a1_classified(&reference);
                note_out_of_grid(&mut report, "comment/outOfGrid", &parsed);
                if let Some(at) = parsed.ok() {
                    sheet.comments.push(CellComment::note(at, text, author));
                }
            }
        }

        if !worksheet.hyperlinks.is_empty() {
            let rels = package.relationships_of(&part, &limits)?;
            for raw in &worksheet.hyperlinks {
                let parsed = parse_range_classified(&raw.reference);
                note_out_of_grid(&mut report, "hyperlink/outOfGrid", &parsed);
                let Some(range) = parsed.ok() else {
                    continue;
                };
                let target = raw.rel_id.as_ref().and_then(|id| {
                    rels.iter()
                        .find(|r| &r.id == id)
                        .filter(|r| r.external)
                        .map(|r| r.target.clone())
                });
                if target.is_none() && raw.location.is_none() {
                    continue;
                }
                sheet.hyperlinks.push(crate::sheets::model::Hyperlink {
                    range,
                    target,
                    location: raw.location.clone(),
                    tooltip: raw.tooltip.clone(),
                    display: raw.display.clone(),
                });
            }
        }

        let table_ids = parse_table_parts(&xml)?;
        if !table_ids.is_empty() {
            let rels = package.relationships_of(&part, &limits)?;
            for id in table_ids {
                let Some(rel) = rels.iter().find(|r| r.id == id) else {
                    continue;
                };
                let target = resolve_part(&part, &rel.target);
                if !package.contains(&target) {
                    continue;
                }
                let txml = package.read_part(&target)?;
                let Some(raw) = parse_table(&txml)? else {
                    continue;
                };
                let parsed = raw
                    .attrs
                    .get("ref")
                    .map_or(Parsed::Malformed, |r| parse_range_classified(r));
                note_out_of_grid(&mut report, "table/outOfGrid", &parsed);
                let Some(range) = parsed.ok() else {
                    continue;
                };
                let attr_u32 = |k: &str, default: u32| {
                    raw.attrs
                        .get(k)
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(default)
                };
                let name = raw.attrs.get("name").cloned().unwrap_or_default();
                let mut attrs = raw.attrs.clone();
                for key in [
                    "ref",
                    "name",
                    "displayName",
                    "id",
                    "headerRowCount",
                    "totalsRowCount",
                ] {
                    attrs.remove(key);
                }
                sheet.tables.push(crate::sheets::model::Table {
                    id: attr_u32("id", 1),
                    display_name: raw
                        .attrs
                        .get("displayName")
                        .cloned()
                        .unwrap_or_else(|| name.clone()),
                    name,
                    range,
                    header_row_count: attr_u32("headerRowCount", 1),
                    totals_row_count: attr_u32("totalsRowCount", 0),
                    columns: raw.columns,
                    auto_filter: raw
                        .auto_filter_ref
                        .as_deref()
                        .and_then(|r| build_auto_filter(r, raw.filter_columns)),
                    style: raw.style,
                    attrs,
                });
            }
        }

        let threaded_part = package
            .related_part(&part, THREADED_COMMENTS_REL_SUFFIX, &limits)?
            .filter(|p| package.contains(p));
        if let Some(threaded_part) = threaded_part {
            let txml = package.read_part(&threaded_part)?;
            let raw = parse_threaded_comments(&txml)?;
            merge_threaded_comments(&mut sheet, raw, &persons);
        }

        let drawn = read_sheet_drawings(&mut package, &part, &mut report)?;
        sheet.charts = drawn.0;
        sheet.images = drawn.1;
        sheet.assign_chart_ids();

        workbook.sheets.push(sheet);
    }

    let sheet_parts: Vec<String> = package.sheets().iter().map(|s| s.part.clone()).collect();
    retain_unmodelled(&mut package, &mut workbook, &sheet_parts, &mut report)?;
    if workbook.is_signed() {
        report.record(
            "signature",
            ModelOutcome::Omitted,
            RetentionOutcome::Preserved,
        );
    }

    let workbook_part = package.workbook_part().to_owned();
    let workbook_xml = package.read_part(&workbook_part)?;
    workbook.date1904 = parse_date1904(&workbook_xml)?;
    workbook.settings = parse_workbook_settings(&workbook_xml)?;
    workbook.retained_refs = parse_retained_refs(&workbook_xml)?;
    let names = parse_defined_names(&workbook_xml)?;
    budget.defined_names(names.len())?;
    for (name, local_sheet, refers_to, comment, attributes) in names {
        let (formula, outcome) = match parse_formula(&refers_to) {
            Ok(formula) if !expr_within_grid(&formula, ABSOLUTE) => {
                report.record(
                    "definedName/outOfGrid",
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained,
                );
                continue;
            }
            Ok(formula) => (
                formula,
                (ModelOutcome::Mapped, RetentionOutcome::NotApplicable),
            ),
            Err(_) => (
                Expr::Raw(refers_to.clone()),
                (ModelOutcome::Degraded, RetentionOutcome::Preserved),
            ),
        };
        let sheet = local_sheet.and_then(|i| sheet_ids_by_index.get(i as usize).copied());
        workbook.defined_names.push(DefinedName {
            name,
            sheet,
            formula,
            comment,
            attributes,
        });
        report.record("definedName", outcome.0, outcome.1);
    }

    read_pivots(&mut package, &mut workbook, &mut report)?;

    workbook.strings.preserve_all();

    workbook.validate()?;
    Ok(Import { workbook, report })
}

fn map_value(
    raw: &RawCell,
    shared: &[StringId],
    workbook: &mut Workbook,
    report: &mut CompatibilityReport,
) -> CellValue {
    match raw.cell_type.as_deref() {
        None | Some("n") => raw
            .value
            .as_deref()
            .and_then(|s| s.parse::<f64>().ok())
            .map(CellValue::Number)
            .unwrap_or(CellValue::Empty),
        Some("b") => CellValue::Bool(raw.value.as_deref() == Some("1")),
        Some("s") => match raw
            .value
            .as_deref()
            .and_then(|s| s.parse::<usize>().ok())
            .and_then(|i| shared.get(i).copied())
        {
            Some(id) => CellValue::SharedString(id),
            None => {
                report.record("s", ModelOutcome::Omitted, RetentionOutcome::NotRetained);
                CellValue::Empty
            }
        },
        Some("str") => raw
            .value
            .as_deref()
            .map(|s| CellValue::InlineString(workbook.intern_string(s)))
            .unwrap_or(CellValue::Empty),
        Some("inlineStr") => raw
            .inline
            .as_deref()
            .map(|s| CellValue::InlineString(workbook.intern_string(s)))
            .unwrap_or(CellValue::Empty),
        Some("e") => match raw.value.as_deref().and_then(parse_error) {
            Some(error) => CellValue::Error(error),
            None => {
                report.record("e", ModelOutcome::Omitted, RetentionOutcome::NotRetained);
                CellValue::Empty
            }
        },
        Some(other) => {
            report.record(other, ModelOutcome::Omitted, RetentionOutcome::NotRetained);
            CellValue::Empty
        }
    }
}

fn parse_error(token: &str) -> Option<ErrorValue> {
    Some(match token {
        "#REF!" => ErrorValue::Ref,
        "#VALUE!" => ErrorValue::Value,
        "#DIV/0!" => ErrorValue::Div0,
        "#N/A" => ErrorValue::Na,
        "#NAME?" => ErrorValue::Name,
        "#NULL!" => ErrorValue::Null,
        "#NUM!" => ErrorValue::Num,
        "#SPILL!" => ErrorValue::Spill,
        "#CALC!" => ErrorValue::Calc,
        "#BUSY!" => ErrorValue::Busy,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;

fn build_auto_filter(reference: &str, columns: Vec<read::RawFilterColumn>) -> Option<AutoFilter> {
    let range = a1::parse_range(reference)?;
    let mut filter = AutoFilter::new(range);
    for fc in columns {
        let rule = if let Some((element, attrs)) = fc.unevaluated.clone() {
            FilterRule::Unevaluated { element, attrs }
        } else if fc.saw_filters {
            let mut values = fc.values;
            if fc.blank {
                values.push(String::new());
            }
            if values.is_empty() {
                continue;
            }
            FilterRule::Values(values)
        } else {
            let mut ops = fc.custom.into_iter().map(|(op, value)| CustomFilter {
                op: FilterOp::from_ooxml(&op),
                value,
            });
            let Some(first) = ops.next() else {
                continue;
            };
            FilterRule::Custom {
                first,
                second: ops.next(),
                and: fc.custom_and,
            }
        };
        filter.rules.insert(fc.col_id, rule);
    }
    Some(filter)
}
