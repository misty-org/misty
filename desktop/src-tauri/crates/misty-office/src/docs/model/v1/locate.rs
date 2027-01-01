// SPDX-License-Identifier: Apache-2.0

use std::cell::Cell;

use super::{
    BlockNode, Document, GroupChild, HeaderFooterId, InlineDescent, InlineDescentMut, InlineNode,
    NoteId, Paragraph, Table, inline_descent, inline_descent_mut,
};
use crate::docs::model::NodeId;

const SLOTS: usize = 16;

const MAX_ROUTE_STEPS: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RouteSurface {
    Body,
    Header(HeaderFooterId),
    Footer(HeaderFooterId),
    Footnote(NoteId),
    Endnote(NoteId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ParagraphRoute {
    surface: RouteSurface,
    steps: [u32; MAX_ROUTE_STEPS],
    len: u8,
}

impl ParagraphRoute {
    fn steps(&self) -> &[u32] {
        &self.steps[..usize::from(self.len)]
    }
}

type Entry = (NodeId, NodeId, ParagraphRoute);

std::thread_local! {
    static ROUTES: [Cell<Option<Entry>>; SLOTS] =
        const { [const { Cell::new(None) }; SLOTS] };

    static ROUTE_BLOCK_VISITS: Cell<u64> = const { Cell::new(0) };
}

#[allow(clippy::cast_possible_truncation)]
fn slot(document: NodeId, id: NodeId) -> usize {
    ((document.as_u128() ^ id.as_u128()) as usize) % SLOTS
}

fn hint(document: NodeId, id: NodeId) -> Option<ParagraphRoute> {
    match ROUTES.with(|slots| slots[slot(document, id)].get()) {
        Some((owner, cached, route)) if owner == document && cached == id => Some(route),
        _ => None,
    }
}

fn record(document: NodeId, id: NodeId, route: ParagraphRoute) {
    ROUTES.with(|slots| slots[slot(document, id)].set(Some((document, id, route))));
}

#[must_use]
pub fn route_block_visits() -> u64 {
    ROUTE_BLOCK_VISITS.with(Cell::get)
}

pub fn reset_route_block_visits() {
    ROUTE_BLOCK_VISITS.with(|visits| visits.set(0));
}

fn note_blocks(n: usize) {
    ROUTE_BLOCK_VISITS.with(|visits| visits.set(visits.get().saturating_add(n as u64)));
}

impl Document {
    #[must_use]
    pub fn paragraph(&self, id: NodeId) -> Option<&Paragraph> {
        if let Some(route) = hint(self.id(), id)
            && let Some(found) = resolve(self, route.surface, route.steps(), id)
        {
            return Some(found);
        }
        let (surface, steps) = locate(self, id)?;
        if let Some(route) = route_from(surface, &steps) {
            record(self.id(), id, route);
        }
        resolve(self, surface, &steps, id)
    }

    pub fn paragraph_mut(&mut self, id: NodeId) -> Option<&mut Paragraph> {
        let document = self.id();
        let hinted = hint(document, id)
            .filter(|route| resolve(self, route.surface, route.steps(), id).is_some());
        let (surface, steps) = match hinted {
            Some(route) => (route.surface, route.steps().to_vec()),
            None => {
                let (surface, steps) = locate(self, id)?;
                if let Some(route) = route_from(surface, &steps) {
                    record(document, id, route);
                }
                (surface, steps)
            }
        };
        resolve_mut(self, surface, &steps, id)
    }

    fn route_blocks(&self, surface: RouteSurface) -> Option<&[BlockNode]> {
        match surface {
            RouteSurface::Body => Some(self.body()),
            RouteSurface::Header(key) => self
                .definitions()
                .headers
                .get(&key)
                .map(|header| header.blocks.as_slice()),
            RouteSurface::Footer(key) => self
                .definitions()
                .footers
                .get(&key)
                .map(|footer| footer.blocks.as_slice()),
            RouteSurface::Footnote(key) => self
                .definitions()
                .footnotes
                .get(&key)
                .map(|note| note.blocks.as_slice()),
            RouteSurface::Endnote(key) => self
                .definitions()
                .endnotes
                .get(&key)
                .map(|note| note.blocks.as_slice()),
        }
    }

    fn route_blocks_mut(&mut self, surface: RouteSurface) -> Option<&mut [BlockNode]> {
        match surface {
            RouteSurface::Body => Some(self.body_mut().as_mut_slice()),
            RouteSurface::Header(key) => self
                .definitions_mut()
                .headers
                .get_mut(&key)
                .map(|header| header.blocks.as_mut_slice()),
            RouteSurface::Footer(key) => self
                .definitions_mut()
                .footers
                .get_mut(&key)
                .map(|footer| footer.blocks.as_mut_slice()),
            RouteSurface::Footnote(key) => self
                .definitions_mut()
                .footnotes
                .get_mut(&key)
                .map(|note| note.blocks.as_mut_slice()),
            RouteSurface::Endnote(key) => self
                .definitions_mut()
                .endnotes
                .get_mut(&key)
                .map(|note| note.blocks.as_mut_slice()),
        }
    }
}

fn resolve<'a>(
    document: &'a Document,
    surface: RouteSurface,
    steps: &[u32],
    id: NodeId,
) -> Option<&'a Paragraph> {
    let blocks = document.route_blocks(surface)?;
    let found = resolve_in_blocks(blocks, steps)?;
    (found.id == id).then_some(found)
}

fn resolve_mut<'a>(
    document: &'a mut Document,
    surface: RouteSurface,
    steps: &[u32],
    id: NodeId,
) -> Option<&'a mut Paragraph> {
    let blocks = document.route_blocks_mut(surface)?;
    let found = resolve_in_blocks_mut(blocks, steps)?;
    (found.id == id).then_some(found)
}

fn resolve_in_blocks<'a>(blocks: &'a [BlockNode], steps: &[u32]) -> Option<&'a Paragraph> {
    let (&first, rest) = steps.split_first()?;
    match blocks.get(first as usize)? {
        BlockNode::Paragraph(paragraph) if rest.is_empty() => Some(paragraph),
        BlockNode::Paragraph(paragraph) => resolve_in_inlines(&paragraph.inlines, rest),
        BlockNode::Table(table) => {
            let (&row, rest) = rest.split_first()?;
            let (&cell, rest) = rest.split_first()?;
            let cell = table.rows.get(row as usize)?.cells.get(cell as usize)?;
            resolve_in_blocks(&cell.blocks, rest)
        }
        BlockNode::Sdt(sdt) => resolve_in_blocks(&sdt.blocks, rest),
        BlockNode::AltChunk(_) => None,
    }
}

fn resolve_in_blocks_mut<'a>(
    blocks: &'a mut [BlockNode],
    steps: &[u32],
) -> Option<&'a mut Paragraph> {
    let (&first, rest) = steps.split_first()?;
    match blocks.get_mut(first as usize)? {
        BlockNode::Paragraph(paragraph) => {
            if rest.is_empty() {
                Some(paragraph)
            } else {
                resolve_in_inlines_mut(&mut paragraph.inlines, rest)
            }
        }
        BlockNode::Table(table) => {
            let (&row, rest) = rest.split_first()?;
            let (&cell, rest) = rest.split_first()?;
            let cell = table
                .rows
                .get_mut(row as usize)?
                .cells
                .get_mut(cell as usize)?;
            resolve_in_blocks_mut(&mut cell.blocks, rest)
        }
        BlockNode::Sdt(sdt) => resolve_in_blocks_mut(&mut sdt.blocks, rest),
        BlockNode::AltChunk(_) => None,
    }
}

fn resolve_in_inlines<'a>(inlines: &'a [InlineNode], steps: &[u32]) -> Option<&'a Paragraph> {
    let (&first, rest) = steps.split_first()?;
    match inline_descent(inlines.get(first as usize)?) {
        InlineDescent::Inlines(nested) => resolve_in_inlines(nested, rest),
        InlineDescent::Blocks(blocks) => resolve_in_blocks(blocks, rest),
        InlineDescent::Group(children) => resolve_in_group(children, rest),
        InlineDescent::Leaf => None,
    }
}

fn resolve_in_inlines_mut<'a>(
    inlines: &'a mut [InlineNode],
    steps: &[u32],
) -> Option<&'a mut Paragraph> {
    let (&first, rest) = steps.split_first()?;
    match inline_descent_mut(inlines.get_mut(first as usize)?) {
        InlineDescentMut::Inlines(nested) => resolve_in_inlines_mut(nested, rest),
        InlineDescentMut::Blocks(blocks) => resolve_in_blocks_mut(blocks, rest),
        InlineDescentMut::Group(children) => resolve_in_group_mut(children, rest),
        InlineDescentMut::Leaf => None,
    }
}

fn resolve_in_group<'a>(children: &'a [GroupChild], steps: &[u32]) -> Option<&'a Paragraph> {
    let (&first, rest) = steps.split_first()?;
    match children.get(first as usize)? {
        GroupChild::TextBox(text_box) => resolve_in_blocks(&text_box.blocks, rest),
        GroupChild::Group(nested) => resolve_in_group(&nested.children, rest),
        GroupChild::Picture(_) | GroupChild::Shape(_) => None,
    }
}

fn resolve_in_group_mut<'a>(
    children: &'a mut [GroupChild],
    steps: &[u32],
) -> Option<&'a mut Paragraph> {
    let (&first, rest) = steps.split_first()?;
    match children.get_mut(first as usize)? {
        GroupChild::TextBox(text_box) => resolve_in_blocks_mut(&mut text_box.blocks, rest),
        GroupChild::Group(nested) => resolve_in_group_mut(&mut nested.children, rest),
        GroupChild::Picture(_) | GroupChild::Shape(_) => None,
    }
}

std::thread_local! {
    static TABLE_ROUTES: [Cell<Option<Entry>>; SLOTS] =
        const { [const { Cell::new(None) }; SLOTS] };
}

fn table_hint(document: NodeId, id: NodeId) -> Option<ParagraphRoute> {
    match TABLE_ROUTES.with(|slots| slots[slot(document, id)].get()) {
        Some((owner, cached, route)) if owner == document && cached == id => Some(route),
        _ => None,
    }
}

fn table_record(document: NodeId, id: NodeId, route: ParagraphRoute) {
    TABLE_ROUTES.with(|slots| slots[slot(document, id)].set(Some((document, id, route))));
}

impl Document {
    #[must_use]
    pub fn table(&self, id: NodeId) -> Option<&Table> {
        if let Some(route) = table_hint(self.id(), id)
            && let Some(found) = resolve_table(self, route.surface, route.steps(), id)
        {
            return Some(found);
        }
        let (surface, steps) = locate_table(self, id)?;
        if let Some(route) = route_from(surface, &steps) {
            table_record(self.id(), id, route);
        }
        resolve_table(self, surface, &steps, id)
    }

    pub fn table_mut(&mut self, id: NodeId) -> Option<&mut Table> {
        let document = self.id();
        let hinted = table_hint(document, id)
            .filter(|route| resolve_table(self, route.surface, route.steps(), id).is_some());
        let (surface, steps) = match hinted {
            Some(route) => (route.surface, route.steps().to_vec()),
            None => {
                let (surface, steps) = locate_table(self, id)?;
                if let Some(route) = route_from(surface, &steps) {
                    table_record(document, id, route);
                }
                (surface, steps)
            }
        };
        let blocks = self.route_blocks_mut(surface)?;
        let found = resolve_table_in_blocks_mut(blocks, &steps)?;
        (found.id == id).then_some(found)
    }

    pub fn hint_body_block(&self, index: usize) {
        let Ok(step) = u32::try_from(index) else {
            return;
        };
        let Some(route) = route_from(RouteSurface::Body, &[step]) else {
            return;
        };
        match self.body().get(index) {
            Some(BlockNode::Paragraph(paragraph)) => record(self.id(), paragraph.id, route),
            Some(BlockNode::Table(table)) => table_record(self.id(), table.id, route),
            _ => {}
        }
    }
}

fn resolve_table<'a>(
    document: &'a Document,
    surface: RouteSurface,
    steps: &[u32],
    id: NodeId,
) -> Option<&'a Table> {
    let found = resolve_table_in_blocks(document.route_blocks(surface)?, steps)?;
    (found.id == id).then_some(found)
}

fn resolve_table_in_blocks<'a>(blocks: &'a [BlockNode], steps: &[u32]) -> Option<&'a Table> {
    let (&first, rest) = steps.split_first()?;
    match blocks.get(first as usize)? {
        BlockNode::Table(table) if rest.is_empty() => Some(table),
        BlockNode::Table(table) => {
            let (&row, rest) = rest.split_first()?;
            let (&cell, rest) = rest.split_first()?;
            let cell = table.rows.get(row as usize)?.cells.get(cell as usize)?;
            resolve_table_in_blocks(&cell.blocks, rest)
        }
        BlockNode::Sdt(sdt) => resolve_table_in_blocks(&sdt.blocks, rest),
        BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => None,
    }
}

fn resolve_table_in_blocks_mut<'a>(
    blocks: &'a mut [BlockNode],
    steps: &[u32],
) -> Option<&'a mut Table> {
    let (&first, rest) = steps.split_first()?;
    match blocks.get_mut(first as usize)? {
        BlockNode::Table(table) => {
            if rest.is_empty() {
                return Some(table);
            }
            let (&row, rest) = rest.split_first()?;
            let (&cell, rest) = rest.split_first()?;
            let cell = table
                .rows
                .get_mut(row as usize)?
                .cells
                .get_mut(cell as usize)?;
            resolve_table_in_blocks_mut(&mut cell.blocks, rest)
        }
        BlockNode::Sdt(sdt) => resolve_table_in_blocks_mut(&mut sdt.blocks, rest),
        BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => None,
    }
}

fn locate_table(document: &Document, id: NodeId) -> Option<(RouteSurface, Vec<u32>)> {
    fn walk(blocks: &[BlockNode], id: NodeId, steps: &mut Vec<u32>) -> bool {
        note_blocks(blocks.len());
        for (index, block) in blocks.iter().enumerate() {
            let Ok(index) = u32::try_from(index) else {
                return false;
            };
            steps.push(index);
            match block {
                BlockNode::Table(table) if table.id == id => return true,
                BlockNode::Table(table) => {
                    for (r, row) in table.rows.iter().enumerate() {
                        for (c, cell) in row.cells.iter().enumerate() {
                            let (Ok(r), Ok(c)) = (u32::try_from(r), u32::try_from(c)) else {
                                return false;
                            };
                            steps.extend([r, c]);
                            if walk(&cell.blocks, id, steps) {
                                return true;
                            }
                            steps.truncate(steps.len() - 2);
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if walk(&sdt.blocks, id, steps) {
                        return true;
                    }
                }
                BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
            }
            steps.pop();
        }
        false
    }
    let mut steps = Vec::with_capacity(MAX_ROUTE_STEPS);
    for surface in surfaces(document) {
        let Some(blocks) = document.route_blocks(surface) else {
            continue;
        };
        steps.clear();
        if walk(blocks, id, &mut steps) {
            return Some((surface, steps));
        }
    }
    None
}

fn surfaces(document: &Document) -> Vec<RouteSurface> {
    let definitions = document.definitions();
    let mut out = vec![RouteSurface::Body];
    out.extend(
        definitions
            .headers
            .iter()
            .map(|(key, _)| RouteSurface::Header(*key)),
    );
    out.extend(
        definitions
            .footers
            .iter()
            .map(|(key, _)| RouteSurface::Footer(*key)),
    );
    out.extend(
        definitions
            .footnotes
            .iter()
            .map(|(key, _)| RouteSurface::Footnote(*key)),
    );
    out.extend(
        definitions
            .endnotes
            .iter()
            .map(|(key, _)| RouteSurface::Endnote(*key)),
    );
    out
}

fn locate(document: &Document, id: NodeId) -> Option<(RouteSurface, Vec<u32>)> {
    let mut steps = Vec::with_capacity(MAX_ROUTE_STEPS);
    let mut surfaces: Vec<RouteSurface> = vec![RouteSurface::Body];
    let definitions = document.definitions();
    surfaces.extend(
        definitions
            .headers
            .iter()
            .map(|(key, _)| RouteSurface::Header(*key)),
    );
    surfaces.extend(
        definitions
            .footers
            .iter()
            .map(|(key, _)| RouteSurface::Footer(*key)),
    );
    surfaces.extend(
        definitions
            .footnotes
            .iter()
            .map(|(key, _)| RouteSurface::Footnote(*key)),
    );
    surfaces.extend(
        definitions
            .endnotes
            .iter()
            .map(|(key, _)| RouteSurface::Endnote(*key)),
    );
    for surface in surfaces {
        let Some(blocks) = document.route_blocks(surface) else {
            continue;
        };
        steps.clear();
        if locate_in_blocks(blocks, id, &mut steps) {
            return Some((surface, steps));
        }
    }
    None
}

fn route_from(surface: RouteSurface, steps: &[u32]) -> Option<ParagraphRoute> {
    if steps.is_empty() || steps.len() > MAX_ROUTE_STEPS {
        return None;
    }
    let mut recorded = [0u32; MAX_ROUTE_STEPS];
    recorded[..steps.len()].copy_from_slice(steps);
    Some(ParagraphRoute {
        surface,
        steps: recorded,
        len: u8::try_from(steps.len()).ok()?,
    })
}

fn locate_in_blocks(blocks: &[BlockNode], id: NodeId, steps: &mut Vec<u32>) -> bool {
    note_blocks(blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        let index = match u32::try_from(index) {
            Ok(index) => index,
            Err(_) => return false,
        };
        steps.push(index);
        let found = match block {
            BlockNode::Paragraph(paragraph) => {
                paragraph.id == id || locate_in_inlines(&paragraph.inlines, id, steps)
            }
            BlockNode::Table(table) => locate_in_table(table, id, steps),
            BlockNode::Sdt(sdt) => locate_in_blocks(&sdt.blocks, id, steps),
            BlockNode::AltChunk(_) => false,
        };
        if found {
            return true;
        }
        steps.pop();
    }
    false
}

fn locate_in_table(table: &Table, id: NodeId, steps: &mut Vec<u32>) -> bool {
    for (row_index, row) in table.rows.iter().enumerate() {
        let Ok(row_index) = u32::try_from(row_index) else {
            return false;
        };
        for (cell_index, cell) in row.cells.iter().enumerate() {
            let Ok(cell_index) = u32::try_from(cell_index) else {
                return false;
            };
            steps.push(row_index);
            steps.push(cell_index);
            if locate_in_blocks(&cell.blocks, id, steps) {
                return true;
            }
            steps.pop();
            steps.pop();
        }
    }
    false
}

fn locate_in_inlines(inlines: &[InlineNode], id: NodeId, steps: &mut Vec<u32>) -> bool {
    for (index, inline) in inlines.iter().enumerate() {
        let Ok(index) = u32::try_from(index) else {
            return false;
        };
        steps.push(index);
        let found = match inline_descent(inline) {
            InlineDescent::Inlines(nested) => locate_in_inlines(nested, id, steps),
            InlineDescent::Blocks(blocks) => locate_in_blocks(blocks, id, steps),
            InlineDescent::Group(children) => locate_in_group(children, id, steps),
            InlineDescent::Leaf => false,
        };
        if found {
            return true;
        }
        steps.pop();
    }
    false
}

fn locate_in_group(children: &[GroupChild], id: NodeId, steps: &mut Vec<u32>) -> bool {
    for (index, child) in children.iter().enumerate() {
        let Ok(index) = u32::try_from(index) else {
            return false;
        };
        steps.push(index);
        let found = match child {
            GroupChild::TextBox(text_box) => locate_in_blocks(&text_box.blocks, id, steps),
            GroupChild::Group(nested) => locate_in_group(&nested.children, id, steps),
            GroupChild::Picture(_) | GroupChild::Shape(_) => false,
        };
        if found {
            return true;
        }
        steps.pop();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::{
        BlockSdt, Definitions, Extent, GroupTextBox, GroupTransform, HeaderFooter, PointEmu, Run,
        RunProperties, SdtProperties, ShapeGeometry, Table, TableCell, TableCellProperties,
        TableProperties, TableRow, TableRowProperties, TextBox, TextBoxBodyProperties,
        WordprocessingGroup,
    };
    use super::{
        BlockNode, Document, GroupChild, HeaderFooterId, InlineNode, Paragraph,
        reset_route_block_visits, route_block_visits,
    };
    use crate::docs::model::{IdGenerator, NodeId};

    struct Nested {
        document: Document,
        body: NodeId,
        cell: NodeId,
        control: NodeId,
        text_box: NodeId,
        grouped: NodeId,
        header: NodeId,
    }

    fn fresh_namespace() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0x1000);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn paragraph(id: NodeId, run: NodeId, text: &str) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id,
            properties: super::super::ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Run(Run {
                id: run,
                text: text.to_owned(),
                properties: RunProperties::default().into(),
            })],
        })
    }

    fn nested() -> Nested {
        let mut ids = IdGenerator::new(fresh_namespace());
        let mut next = || ids.next_id().expect("id");
        let document_id = next();
        let extent = Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        };
        let origin = PointEmu { x_emu: 0, y_emu: 0 };

        let body = next();
        let cell_paragraph = next();
        let control_paragraph = next();
        let box_paragraph = next();
        let grouped_paragraph = next();
        let header_paragraph = next();

        let blocks = vec![
            paragraph(body, next(), "body"),
            BlockNode::Table(Box::new(Table {
                id: next(),
                grid: Vec::new(),
                grid_change: None,
                properties: TableProperties::default(),
                rows: vec![TableRow {
                    id: next(),
                    properties: TableRowProperties::default(),
                    cells: vec![TableCell {
                        id: next(),
                        properties: TableCellProperties::default(),
                        blocks: vec![paragraph(cell_paragraph, next(), "cell")],
                    }],
                }],
            })),
            BlockNode::Sdt(Box::new(BlockSdt {
                id: next(),
                properties: SdtProperties::default(),
                blocks: vec![paragraph(control_paragraph, next(), "control")],
            })),
            BlockNode::Paragraph(Paragraph {
                id: next(),
                properties: super::super::ParagraphProperties::default().into(),
                inlines: vec![
                    InlineNode::Run(Run {
                        id: next(),
                        text: "holder".to_owned(),
                        properties: RunProperties::default().into(),
                    }),
                    InlineNode::TextBox(Box::new(TextBox {
                        hyperlink: None,
                        id: next(),
                        anchor: None,
                        relative_height: None,
                        extent: Some(extent),
                        fill: None,
                        border: None,
                        body_properties: TextBoxBodyProperties::default(),
                        blocks: vec![paragraph(box_paragraph, next(), "boxed")],
                        shadow: None,
                    })),
                ],
            }),
            BlockNode::Paragraph(Paragraph {
                id: next(),
                properties: super::super::ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Group(Box::new(WordprocessingGroup {
                    id: next(),
                    anchor: None,
                    relative_height: None,
                    extent,
                    transform: GroupTransform {
                        offset: origin,
                        extent,
                        child_offset: origin,
                        child_extent: extent,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    },
                    hyperlink: None,
                    children: vec![GroupChild::TextBox(GroupTextBox {
                        hyperlink: None,
                        id: next(),
                        offset: origin,
                        extent,
                        geometry: ShapeGeometry::Rectangle,
                        preset: None,
                        adjustments: Vec::new(),
                        blocks: vec![paragraph(grouped_paragraph, next(), "grouped")],
                        fill: None,
                        border: None,
                        body_properties: TextBoxBodyProperties::default(),
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                        shadow: None,
                    })],
                }))],
            }),
        ];

        let mut definitions = Definitions::default();
        assert!(
            definitions
                .headers
                .insert(
                    HeaderFooterId::new(next()),
                    HeaderFooter {
                        blocks: vec![paragraph(header_paragraph, next(), "header")],
                    },
                )
                .is_none(),
            "the fixture's header key must be fresh"
        );

        Nested {
            document: Document::new(document_id, blocks, definitions).expect("a valid document"),
            body,
            cell: cell_paragraph,
            control: control_paragraph,
            text_box: box_paragraph,
            grouped: grouped_paragraph,
            header: header_paragraph,
        }
    }

    #[test]
    fn a_paragraph_resolves_wherever_it_is_nested() {
        let mut fixture = nested();
        for (position, id) in [
            ("the body", fixture.body),
            ("a table cell", fixture.cell),
            ("a content control", fixture.control),
            ("an inline text box", fixture.text_box),
            ("a text box in a shape group", fixture.grouped),
            ("a header", fixture.header),
        ] {
            assert_eq!(
                fixture.document.paragraph(id).map(|found| found.id),
                Some(id),
                "a paragraph in {position} must resolve"
            );
            assert_eq!(
                fixture.document.paragraph_mut(id).map(|found| found.id),
                Some(id),
                "a paragraph in {position} must resolve for mutation"
            );
        }
        let absent = NodeId::new(0xdead_beef).expect("a non-zero id");
        assert!(fixture.document.paragraph(absent).is_none());
        assert!(fixture.document.paragraph_mut(absent).is_none());
    }

    #[test]
    fn a_repeated_lookup_walks_no_blocks() {
        let mut fixture = nested();
        for (position, id) in [
            ("the body", fixture.body),
            ("a table cell", fixture.cell),
            ("an inline text box", fixture.text_box),
            ("a header", fixture.header),
        ] {
            reset_route_block_visits();
            fixture.document.paragraph_mut(id).expect("resolves cold");
            let cold = route_block_visits();
            assert!(
                cold > 0,
                "the cold lookup for {position} must do the walk this is replacing, or \
                 the measurement is not measuring anything"
            );
            reset_route_block_visits();
            fixture.document.paragraph_mut(id).expect("resolves warm");
            assert_eq!(
                route_block_visits(),
                0,
                "the second lookup for {position} must examine no blocks at all"
            );
        }
    }

    #[test]
    fn lookup_cost_does_not_scale_with_the_document() {
        fn work(blocks: usize) -> (u64, u64) {
            let mut ids = IdGenerator::new(fresh_namespace());
            let document_id = ids.next_id().expect("id");
            let mut body = Vec::new();
            let mut last = None;
            for _ in 0..blocks {
                let id = ids.next_id().expect("id");
                last = Some(id);
                body.push(paragraph(id, ids.next_id().expect("id"), "abcdefgh"));
            }
            let target = last.expect("at least one paragraph");
            let mut document =
                Document::new(document_id, body, Definitions::default()).expect("document");
            reset_route_block_visits();
            document.paragraph_mut(target).expect("resolves cold");
            let cold = route_block_visits();
            reset_route_block_visits();
            document.paragraph_mut(target).expect("resolves warm");
            (cold, route_block_visits())
        }

        let (small_cold, small_warm) = work(256);
        let (large_cold, large_warm) = work(512);
        assert_eq!(
            (small_warm, large_warm),
            (0, 0),
            "a warm lookup must examine no blocks at either size; it read {small_warm} \
             at n and {large_warm} at 2n"
        );
        assert!(
            large_cold >= small_cold * 2 - 4,
            "the measurement cannot see growth: a cold lookup went {small_cold} -> \
             {large_cold}, so the warm result above proves nothing"
        );
    }

    #[test]
    fn a_paragraph_too_deep_to_cache_still_resolves() {
        let mut ids = IdGenerator::new(fresh_namespace());
        let mut next = || ids.next_id().expect("id");
        let document_id = next();
        let deepest = next();
        let levels = super::MAX_ROUTE_STEPS;
        let mut blocks = vec![paragraph(deepest, next(), "the deepest paragraph")];
        for _ in 0..levels {
            blocks = vec![BlockNode::Table(Box::new(Table {
                id: next(),
                grid: Vec::new(),
                grid_change: None,
                properties: TableProperties::default(),
                rows: vec![TableRow {
                    id: next(),
                    properties: TableRowProperties::default(),
                    cells: vec![TableCell {
                        id: next(),
                        properties: TableCellProperties::default(),
                        blocks,
                    }],
                }],
            }))];
        }
        let mut document =
            Document::new(document_id, blocks, Definitions::default()).expect("document");

        assert_eq!(
            document.paragraph(deepest).map(|found| found.id),
            Some(deepest),
            "a paragraph the cache cannot address is still in the document"
        );
        assert_eq!(
            document.paragraph_mut(deepest).map(|found| found.id),
            Some(deepest),
            "and is still editable"
        );
        reset_route_block_visits();
        document.paragraph_mut(deepest).expect("resolves");
        assert!(
            route_block_visits() > 0,
            "an uncacheable paragraph must keep paying the walk rather than appear to \
             be cached"
        );
    }

    #[test]
    fn a_stale_route_answers_correctly_rather_than_wrongly() {
        let mut fixture = nested();
        let target = fixture.body;
        fixture
            .document
            .paragraph_mut(target)
            .expect("resolves, recording the route");

        let mut ids = IdGenerator::new(fresh_namespace());
        let intruder = ids.next_id().expect("id");
        let intruder_run = ids.next_id().expect("id");
        fixture
            .document
            .body_mut()
            .insert(0, paragraph(intruder, intruder_run, "pushed in front"));

        assert_eq!(
            fixture.document.paragraph(target).map(|found| found.id),
            Some(target),
            "the recorded route now points at the intruder, so it must be rejected and \
             re-walked rather than returned"
        );
        assert_eq!(
            fixture.document.paragraph_mut(target).map(|found| found.id),
            Some(target),
            "the same, for the mutable face"
        );
        assert_eq!(
            fixture
                .document
                .paragraph_mut(intruder)
                .map(|found| found.id),
            Some(intruder),
            "and the paragraph that took the cached slot resolves in its own right"
        );
    }

    #[test]
    fn the_route_cache_is_not_part_of_a_documents_value() {
        let mut warm = nested();
        let cold = warm.document.clone();
        warm.document
            .paragraph_mut(warm.body)
            .expect("records a route");
        assert_eq!(
            warm.document, cold,
            "looking a paragraph up must not change what the document IS"
        );
        assert_eq!(
            warm.document.to_json().expect("serializes"),
            cold.to_json().expect("serializes"),
            "and it must not reach the snapshot"
        );
    }

    #[test]
    fn a_document_is_still_send_and_sync() {
        const fn require<T: Send + Sync>() {}
        require::<Document>();
    }
}
