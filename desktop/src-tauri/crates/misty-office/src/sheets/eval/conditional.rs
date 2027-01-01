use std::cell::RefCell;
use std::collections::HashMap;

use crate::sheets::formula::stored::{ABSOLUTE, Origin};
use crate::sheets::formula::{Expr, restore_at};
use crate::sheets::layout::conditional::CfExpressions;
use crate::sheets::model::{CellRef, Sheet, Workbook};

use crate::sheets::eval::Evaluator;

#[derive(Debug)]
pub struct CfExpressionRules<'a> {
    sheet_index: usize,
    programs: Vec<Option<Expr>>,
    answers: RefCell<HashMap<(usize, u32, u32), bool>>,
    evaluator: RefCell<Evaluator<'a>>,
}

impl<'a> CfExpressionRules<'a> {
    #[must_use]
    pub fn new(workbook: &'a Workbook, sheet_index: usize) -> Self {
        let programs = workbook
            .sheets
            .get(sheet_index)
            .map(Self::compile)
            .unwrap_or_default();
        Self {
            sheet_index,
            programs,
            answers: RefCell::new(HashMap::new()),
            evaluator: RefCell::new(Evaluator::new(workbook)),
        }
    }

    fn compile(sheet: &Sheet) -> Vec<Option<Expr>> {
        sheet
            .conditional_formats
            .iter()
            .map(|cf| {
                let formula = cf.rule.formula()?;
                let parsed = crate::sheets::formula::parse(formula).ok()?;
                Some(restore_at(
                    &parsed,
                    ABSOLUTE,
                    Origin::at(cf.range.start.row, cf.range.start.col),
                ))
            })
            .collect()
    }
}

impl CfExpressions for CfExpressionRules<'_> {
    fn matches(&self, rule: usize, row: u32, col: u32) -> bool {
        let Some(Some(program)) = self.programs.get(rule) else {
            return false;
        };
        if let Some(hit) = self.answers.borrow().get(&(rule, row, col)) {
            return *hit;
        }
        let value = self.evaluator.borrow_mut().eval_expr_at(
            self.sheet_index,
            CellRef::new(row, col),
            program,
        );
        let hit = value.as_bool().unwrap_or(false);
        self.answers.borrow_mut().insert((rule, row, col), hit);
        hit
    }
}
