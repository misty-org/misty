use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LineOwner {
    Series,
    Trendline,
    ErrorBars,
}

#[derive(Default)]
pub(super) struct FontDraft {
    pub(super) rich: bool,
    pub(super) paragraphs: u32,
    pub(super) saw_run_properties: bool,
    pub(super) saw_defaults: bool,
    pub(super) defaults: ChartFont,
    pub(super) run: Option<ChartFont>,
    pub(super) in_defaults: bool,
}

impl FontDraft {
    pub(super) fn new(rich: bool) -> Self {
        Self {
            rich,
            ..Self::default()
        }
    }

    pub(super) fn current(&mut self) -> &mut ChartFont {
        if self.in_defaults {
            &mut self.defaults
        } else {
            self.run.get_or_insert_with(ChartFont::default)
        }
    }

    pub(super) fn resolve(self) -> ChartFont {
        match self.run {
            Some(run) => run.over(Some(&self.defaults)),
            None => self.defaults,
        }
    }
}

pub(super) struct TrendlineDraft {
    pub(super) line: Trendline,
    pub(super) start: usize,
    pub(super) malformed: bool,
    pub(super) saw_kind: bool,
}

pub(super) struct ErrorBarsDraft {
    pub(super) bars: ErrorBars,
    pub(super) start: usize,
    pub(super) malformed: bool,
    pub(super) saw_bar_type: bool,
    pub(super) saw_value_type: bool,
}

impl Parser {
    pub(super) fn on_format_start(
        &mut self,
        scope: Scope,
        local: &[u8],
        element: &BytesStart<'_>,
    ) -> Result<Step, ChartDecline> {
        match (scope, local) {
            (Scope::TextBody, b"bodyPr" | b"lstStyle") => {
                let default_rotation =
                    local == b"bodyPr" && self.is_vertical_title_rotation(element);
                if has_attributes(element) && !default_rotation {
                    self.record_unconsumed(local);
                }
                Ok(Step::Push(Scope::Transparent))
            }
            (Scope::TextBody, b"endParaRPr") => {
                let mut attributes = element.attributes();
                let only_default_lang = matches!(
                    (attributes.next(), attributes.next()),
                    (Some(Ok(lang)), None)
                        if lang.key.as_ref() == b"lang" && lang.value.as_ref() == b"en-US"
                );
                if !only_default_lang {
                    self.record_unconsumed(local);
                }
                Ok(Step::Push(Scope::Transparent))
            }
            (Scope::TextBody, b"p") => {
                let later = self.font.as_mut().is_some_and(|font| {
                    font.paragraphs += 1;
                    font.paragraphs > 1
                });
                if later || has_attributes(element) {
                    self.record_unconsumed(local);
                }
                Ok(Step::Push(Scope::TextBody))
            }
            (Scope::TextBody, b"pPr") => {
                if has_attributes(element) {
                    self.record_unconsumed(local);
                }
                Ok(Step::Push(Scope::TextBody))
            }
            (Scope::TextBody, b"defRPr")
                if self
                    .font
                    .as_ref()
                    .is_some_and(|font| font.paragraphs == 1 && !font.saw_defaults) =>
            {
                if let Some(font) = self.font.as_mut() {
                    font.saw_defaults = true;
                    font.in_defaults = true;
                }
                self.read_run_attributes(local, element);
                Ok(Step::Push(Scope::RunProperties))
            }
            (Scope::TextBody, b"rPr")
                if self.font.as_ref().is_some_and(|font| {
                    font.rich && font.paragraphs == 1 && !font.saw_run_properties
                }) =>
            {
                if let Some(font) = self.font.as_mut() {
                    font.saw_run_properties = true;
                    font.in_defaults = false;
                }
                self.read_run_attributes(local, element);
                Ok(Step::Push(Scope::RunProperties))
            }
            (Scope::TextBody, b"r") if self.font.as_ref().is_some_and(|font| font.rich) => {
                Ok(Step::Push(Scope::TextBody))
            }
            (Scope::TextBody, b"fld") if self.font.as_ref().is_some_and(|font| font.rich) => {
                self.record_unconsumed(local);
                Ok(Step::Push(Scope::TextBody))
            }
            (Scope::TextBody, b"t") if self.font.as_ref().is_some_and(|font| font.rich) => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::RunProperties, b"solidFill") => {
                self.fill_target = Some(FillTarget::Font);
                Ok(Step::Push(Scope::SolidFill))
            }
            (Scope::RunProperties, b"latin") => {
                let mut lossy = false;
                for attribute in element.attributes() {
                    match attribute {
                        Ok(attribute) if attribute.key.as_ref() == b"typeface" => {}
                        _ => lossy = true,
                    }
                }
                match attribute_value(element, b"typeface") {
                    Some(face) if !face.is_empty() && face.len() <= MAX_CHART_TYPEFACE_BYTES => {
                        if let Some(font) = self.font.as_mut() {
                            font.current().typeface = Some(face);
                        }
                    }
                    _ => lossy = true,
                }
                if lossy {
                    self.record_unconsumed(local);
                }
                Ok(Step::Leaf)
            }
            (Scope::Trendline | Scope::ErrorBars, b"spPr") => {
                self.fill_target = None;
                Ok(Step::Push(Scope::ShapeProperties))
            }
            (Scope::Trendline, b"name") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::Trendline, b"trendlineType") => {
                let kind = match attribute_value(element, b"val").as_deref() {
                    Some("linear") => Some(TrendlineKind::Linear),
                    Some("exp") => Some(TrendlineKind::Exponential),
                    Some("log") => Some(TrendlineKind::Logarithmic),
                    Some("poly") => Some(TrendlineKind::Polynomial),
                    Some("power") => Some(TrendlineKind::Power),
                    Some("movingAvg") => Some(TrendlineKind::MovingAverage),
                    _ => None,
                };
                if let Some(draft) = self.trendline.as_mut() {
                    match kind {
                        Some(kind) => {
                            draft.line.kind = kind;
                            draft.saw_kind = true;
                        }
                        None => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::Trendline, b"order") => {
                if let Some(draft) = self.trendline.as_mut() {
                    match unsigned(element)
                        .filter(|order| (2..=6).contains(order))
                        .and_then(|order| u8::try_from(order).ok())
                    {
                        Some(order) => draft.line.order = Some(order),
                        None => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::Trendline, b"period") => {
                if let Some(draft) = self.trendline.as_mut() {
                    match unsigned(element).filter(|period| (2..=255).contains(period)) {
                        Some(period) => draft.line.period = Some(period),
                        None => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::Trendline, b"forward" | b"backward" | b"intercept") => {
                let value = verbatim_number(element);
                if let Some(draft) = self.trendline.as_mut() {
                    match value {
                        Some(value) => {
                            let slot = match local {
                                b"forward" => &mut draft.line.forward,
                                b"backward" => &mut draft.line.backward,
                                _ => &mut draft.line.intercept,
                            };
                            *slot = Some(value);
                        }
                        None => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::Trendline, b"dispRSqr" | b"dispEq") => {
                if let Some(draft) = self.trendline.as_mut() {
                    let on = is_true(attribute_value(element, b"val").as_deref());
                    if local == b"dispEq" {
                        draft.line.display_equation = on;
                    } else {
                        draft.line.display_r_squared = on;
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::ErrorBars, b"errDir") => {
                if let Some(draft) = self.error_bars.as_mut() {
                    match attribute_value(element, b"val").as_deref() {
                        Some("x") => draft.bars.direction = Some(ErrorBarDirection::X),
                        Some("y") => draft.bars.direction = Some(ErrorBarDirection::Y),
                        _ => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::ErrorBars, b"errBarType") => {
                if let Some(draft) = self.error_bars.as_mut() {
                    draft.saw_bar_type = true;
                    match attribute_value(element, b"val").as_deref() {
                        Some("both") => draft.bars.bar_type = ErrorBarType::Both,
                        Some("minus") => draft.bars.bar_type = ErrorBarType::Minus,
                        Some("plus") => draft.bars.bar_type = ErrorBarType::Plus,
                        _ => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::ErrorBars, b"errValType") => {
                if let Some(draft) = self.error_bars.as_mut() {
                    draft.saw_value_type = true;
                    match attribute_value(element, b"val").as_deref() {
                        Some("cust") => draft.bars.value_type = ErrorValueType::Custom,
                        Some("fixedVal") => draft.bars.value_type = ErrorValueType::FixedValue,
                        Some("percentage") => draft.bars.value_type = ErrorValueType::Percentage,
                        Some("stdDev") => {
                            draft.bars.value_type = ErrorValueType::StandardDeviation;
                        }
                        Some("stdErr") => draft.bars.value_type = ErrorValueType::StandardError,
                        _ => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::ErrorBars, b"noEndCap") => {
                if let Some(draft) = self.error_bars.as_mut() {
                    draft.bars.no_end_cap = is_true(attribute_value(element, b"val").as_deref());
                }
                Ok(Step::Leaf)
            }
            (Scope::ErrorBars, b"val") => {
                let value = verbatim_number(element);
                if let Some(draft) = self.error_bars.as_mut() {
                    match value {
                        Some(value) => draft.bars.value = Some(value),
                        None => draft.malformed = true,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::ErrorBars, b"plus" | b"minus") => {
                let slot = if local == b"plus" {
                    DataSlot::ErrorPlus
                } else {
                    DataSlot::ErrorMinus
                };
                self.range = Some((slot, DataRange::default()));
                Ok(Step::Push(Scope::DataRef(slot)))
            }
            _ => Ok(Step::Skip),
        }
    }

    pub(super) fn read_run_attributes(&mut self, local: &[u8], element: &BytesStart<'_>) {
        let mut lossy = false;
        let Some(draft) = self.font.as_mut() else {
            return;
        };
        let font = draft.current();
        for attribute in element.attributes() {
            let Ok(attribute) = attribute else {
                lossy = true;
                continue;
            };
            let value = String::from_utf8_lossy(&attribute.value);
            let value = value.as_ref();
            match (attribute.key.as_ref(), value) {
                (b"sz", raw) => match raw.trim().parse::<u32>() {
                    Ok(size) if CHART_FONT_SIZE_RANGE.contains(&size) => font.size = Some(size),
                    _ => lossy = true,
                },
                (b"b" | b"i", raw) => match font_flag(raw) {
                    Some(on) => {
                        if attribute.key.as_ref() == b"b" {
                            font.bold = Some(on);
                        } else {
                            font.italic = Some(on);
                        }
                    }
                    None => lossy = true,
                },
                (b"u", "none") | (b"strike", "noStrike") | (b"baseline" | b"spc", "0") => {}
                _ => lossy = true,
            }
        }
        if lossy {
            self.record_unconsumed(local);
        }
    }

    pub(super) fn commit_text_font(&mut self, local: &[u8]) {
        let Some(draft) = self.font.take() else {
            return;
        };
        let font = Some(draft.resolve()).filter(|font| !font.is_empty());
        if local == b"rich" {
            if let Some(title) = self.title.as_mut()
                && font.is_some()
            {
                title.font = font;
            }
            return;
        }
        let owner = self
            .scopes
            .len()
            .checked_sub(2)
            .and_then(|at| self.scopes.get(at))
            .copied();
        match owner {
            Some(Scope::ChartSpace) => self.chart.font = font,
            Some(Scope::Legend) => {
                if let Some(legend) = self.legend.as_mut() {
                    legend.font = font;
                }
            }
            Some(Scope::Axis) => {
                if let Some(axis) = self.axis.as_mut() {
                    axis.font = font;
                }
            }
            Some(Scope::Title) => {
                if let Some(title) = self.title.as_mut() {
                    title.font = font;
                }
            }
            _ => {}
        }
    }

    pub(super) fn commit_line(&mut self) {
        if let Some(line) = self.line.take()
            && line != ChartLine::default()
        {
            match self.line_owner() {
                Some(LineOwner::Series) => {
                    if let Some(series) = self.series.as_mut() {
                        series.line = Some(line);
                    }
                }
                Some(LineOwner::Trendline) => {
                    if let Some(draft) = self.trendline.as_mut() {
                        draft.line.line = Some(line);
                    }
                }
                Some(LineOwner::ErrorBars) => {
                    if let Some(draft) = self.error_bars.as_mut() {
                        draft.bars.line = Some(line);
                    }
                }
                None => {}
            }
        }
        self.fill_target = Some(FillTarget::SeriesFill);
    }

    pub(super) fn is_vertical_title_rotation(&self, element: &BytesStart<'_>) -> bool {
        let vertical_axis = self.title.is_some()
            && self.axis.as_ref().is_some_and(|axis| {
                matches!(
                    axis.position,
                    Some(AxisPosition::Left | AxisPosition::Right)
                )
            });
        let mut seen = 0;
        let exact = element.attributes().all(|attribute| {
            seen += 1;
            attribute.is_ok_and(|attribute| {
                matches!(
                    (attribute.key.as_ref(), attribute.value.as_ref()),
                    (b"rot", b"-5400000") | (b"vert", b"horz")
                )
            })
        });
        vertical_axis && exact && seen == 2
    }

    pub(super) fn line_owner(&self) -> Option<LineOwner> {
        self.scopes.iter().rev().find_map(|scope| match scope {
            Scope::Series => Some(LineOwner::Series),
            Scope::Trendline => Some(LineOwner::Trendline),
            Scope::ErrorBars => Some(LineOwner::ErrorBars),
            _ => None,
        })
    }

    pub(super) fn begin_series_extra(&mut self, local: &[u8], self_closing: bool) -> Step {
        let trendline = local == b"trendline";
        let name = if trendline { "trendline" } else { "errBars" };
        let admitted = self
            .group
            .as_ref()
            .and_then(|group| GroupDraft::family_of(&group.local))
            .is_some_and(|family| chart_child_rank(ChartContainer::Series(family), name).is_some());
        let Some(series) = self.series.as_ref() else {
            return Step::Skip;
        };
        if !admitted || self_closing {
            return Step::Skip;
        }
        let start = self.event_start;
        if trendline {
            if series.trendlines.len() >= MAX_CHART_TRENDLINES {
                return Step::Lost;
            }
            self.trendline = Some(TrendlineDraft {
                line: Trendline::default(),
                start,
                malformed: false,
                saw_kind: false,
            });
            Step::Push(Scope::Trendline)
        } else {
            if series.error_bars.len() >= MAX_CHART_ERROR_BARS {
                return Step::Lost;
            }
            self.error_bars = Some(ErrorBarsDraft {
                bars: ErrorBars::default(),
                start,
                malformed: false,
                saw_bar_type: false,
                saw_value_type: false,
            });
            Step::Push(Scope::ErrorBars)
        }
    }

    pub(super) fn settle_trendline(&mut self, xml: &[u8], end: usize) {
        let Some(draft) = self.trendline.take() else {
            return;
        };
        let line = &draft.line;
        let valid = !draft.malformed
            && draft.saw_kind
            && (line.kind != TrendlineKind::Polynomial || line.order.is_some())
            && (line.kind != TrendlineKind::MovingAverage || line.period.is_some());
        if valid {
            if let Some(series) = self.series.as_mut() {
                series.trendlines.push(draft.line);
            }
        } else {
            self.carry_whole(xml, draft.start, end, "trendline", &draft.line.retained);
        }
    }

    pub(super) fn settle_error_bars(&mut self, xml: &[u8], end: usize) {
        let Some(draft) = self.error_bars.take() else {
            return;
        };
        if !draft.malformed && draft.saw_bar_type && draft.saw_value_type {
            if let Some(series) = self.series.as_mut() {
                series.error_bars.push(draft.bars);
            }
        } else {
            self.carry_whole(xml, draft.start, end, "errBars", &draft.bars.retained);
        }
    }

    pub(super) fn carry_whole(
        &mut self,
        xml: &[u8],
        start: usize,
        end: usize,
        name: &str,
        inner: &[ChartXml],
    ) {
        let inner: usize = inner.iter().map(|fragment| fragment.xml.len()).sum();
        self.retained_bytes = self.retained_bytes.saturating_sub(inner);
        match self.carry_target(Scope::Series, name) {
            Some(target) => {
                self.captures.push(Capture {
                    start,
                    name: name.to_owned(),
                    target,
                    shadow: false,
                    depth: 0,
                    lossy: false,
                });
                self.finish_capture(xml, end);
            }
            None => self.record_unconsumed(name.as_bytes()),
        }
    }
}

pub(super) fn verbatim_number(element: &BytesStart<'_>) -> Option<String> {
    let raw = attribute_value(element, b"val")?;
    let well_formed = !raw.is_empty()
        && raw.len() <= MAX_CHART_NUMBER_BYTES
        && raw.trim() == raw
        && raw.parse::<f64>().is_ok_and(f64::is_finite);
    well_formed.then_some(raw)
}

pub(super) fn font_flag(raw: &str) -> Option<bool> {
    match raw {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

pub(super) fn is_default_trendline_label(fragment: &str) -> bool {
    let compact: String = fragment
        .split('>')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(">");
    compact
        == r#"<c:trendlineLbl><c:numFmt formatCode="General" sourceLinked="0"/></c:trendlineLbl>"#
}

pub(super) fn has_attributes(element: &BytesStart<'_>) -> bool {
    element.attributes().next().is_some()
}
