use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::sheets::model::value::ErrorValue;

pub const MAX_CUSTOM_FUNCTIONS: usize = 1_000;
pub const MAX_PENDING_CUSTOM_CALLS: usize = 10_000;
pub const MAX_CUSTOM_RESULTS: usize = 100_000;
pub const MAX_CUSTOM_ARG_CELLS: usize = 100_000;
pub const MAX_CUSTOM_PARAMS: usize = 255;
pub const MAX_CUSTOM_TEXT_CHARS: usize = 1_024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomFunctionSpec {
    pub name: String,
    pub version: String,
    pub min_args: usize,
    pub max_args: usize,
    pub volatile: bool,
    pub description: String,
    pub params: Vec<CustomParam>,
    pub returns: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomParam {
    pub name: String,
    pub kind: String,
    pub optional: bool,
    pub description: String,
}

#[derive(Debug, Clone)]
pub enum CustomValue {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(ErrorValue),
    Array {
        rows: usize,
        cols: usize,
        cells: Vec<CustomValue>,
    },
}

impl CustomValue {
    fn bits(n: f64) -> u64 {
        if n == 0.0 { 0 } else { n.to_bits() }
    }

    #[must_use]
    pub fn cell_count(&self) -> usize {
        match self {
            CustomValue::Array { cells, .. } => cells.len(),
            _ => 1,
        }
    }
}

impl PartialEq for CustomValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (CustomValue::Empty, CustomValue::Empty) => true,
            (CustomValue::Number(a), CustomValue::Number(b)) => Self::bits(*a) == Self::bits(*b),
            (CustomValue::Text(a), CustomValue::Text(b)) => a == b,
            (CustomValue::Bool(a), CustomValue::Bool(b)) => a == b,
            (CustomValue::Error(a), CustomValue::Error(b)) => a == b,
            (
                CustomValue::Array {
                    rows: r1,
                    cols: c1,
                    cells: a,
                },
                CustomValue::Array {
                    rows: r2,
                    cols: c2,
                    cells: b,
                },
            ) => r1 == r2 && c1 == c2 && a == b,
            _ => false,
        }
    }
}

impl Eq for CustomValue {}

impl Hash for CustomValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        core::mem::discriminant(self).hash(state);
        match self {
            CustomValue::Empty => {}
            CustomValue::Number(n) => Self::bits(*n).hash(state),
            CustomValue::Text(s) => s.hash(state),
            CustomValue::Bool(b) => b.hash(state),
            CustomValue::Error(e) => e.hash(state),
            CustomValue::Array { rows, cols, cells } => {
                rows.hash(state);
                cols.hash(state);
                cells.hash(state);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CustomCallKey {
    pub name: String,
    pub version: String,
    pub cell: (usize, u32, u32),
    pub address: String,
    pub args: Vec<CustomValue>,
    pub arg_addresses: Vec<Option<String>>,
    pub epoch: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCustomCall {
    pub ticket: u64,
    pub key: CustomCallKey,
}

static INSTANCES: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct CustomFunctionRuntime {
    instance: u64,
    library_generation: u64,
    functions: BTreeMap<String, CustomFunctionSpec>,
    results: HashMap<CustomCallKey, CustomValue>,
    order: VecDeque<CustomCallKey>,
    queue: VecDeque<CustomCallKey>,
    wanted: HashSet<CustomCallKey>,
    in_flight: BTreeMap<u64, CustomCallKey>,
    next_ticket: u64,
    deferred: BTreeSet<(usize, u32, u32)>,
}

impl Default for CustomFunctionRuntime {
    fn default() -> Self {
        Self {
            instance: INSTANCES.fetch_add(1, Ordering::Relaxed),
            library_generation: 0,
            functions: BTreeMap::new(),
            results: HashMap::new(),
            order: VecDeque::new(),
            queue: VecDeque::new(),
            wanted: HashSet::new(),
            in_flight: BTreeMap::new(),
            next_ticket: 1,
            deferred: BTreeSet::new(),
        }
    }
}

impl PartialEq for CustomFunctionRuntime {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomFunctionError(pub String);

impl core::fmt::Display for CustomFunctionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CustomFunctionError {}

#[must_use]
pub fn is_valid_custom_function_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    name.len() <= 255
        && (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

impl CustomFunctionRuntime {
    #[must_use]
    pub fn instance(&self) -> u64 {
        self.instance
    }

    #[must_use]
    pub fn library_generation(&self) -> u64 {
        self.library_generation
    }

    pub fn note_library_changed(&mut self) {
        self.library_generation = self.library_generation.wrapping_add(1);
    }

    pub fn register(&mut self, specs: Vec<CustomFunctionSpec>) -> Result<(), CustomFunctionError> {
        if specs.len() > MAX_CUSTOM_FUNCTIONS {
            return Err(CustomFunctionError(format!(
                "more than {MAX_CUSTOM_FUNCTIONS} custom functions"
            )));
        }
        let mut functions = BTreeMap::new();
        for mut spec in specs {
            spec.name = spec.name.to_ascii_uppercase();
            if !is_valid_custom_function_name(&spec.name) {
                return Err(CustomFunctionError(format!(
                    "{:?} is not a function name",
                    spec.name
                )));
            }
            if spec.min_args > spec.max_args || spec.max_args > MAX_CUSTOM_PARAMS {
                return Err(CustomFunctionError(format!(
                    "{}: invalid argument count",
                    spec.name
                )));
            }
            let long = |s: &str| s.chars().count() > MAX_CUSTOM_TEXT_CHARS;
            if long(&spec.version)
                || long(&spec.description)
                || long(&spec.returns)
                || spec.params.len() > MAX_CUSTOM_PARAMS
                || spec
                    .params
                    .iter()
                    .any(|p| long(&p.name) || long(&p.kind) || long(&p.description))
            {
                return Err(CustomFunctionError(format!("{}: too large", spec.name)));
            }
            let name = spec.name.clone();
            if functions.insert(name.clone(), spec).is_some() {
                return Err(CustomFunctionError(format!("{name} is registered twice")));
            }
        }
        let instance = self.instance;
        let library_generation = self.library_generation;
        *self = Self {
            instance,
            library_generation,
            functions,
            ..Self::default()
        };
        self.instance = instance;
        Ok(())
    }

    #[must_use]
    pub fn spec(&self, name: &str) -> Option<&CustomFunctionSpec> {
        self.functions.get(name)
    }

    pub fn functions(&self) -> impl Iterator<Item = &CustomFunctionSpec> {
        self.functions.values()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    #[must_use]
    pub fn lookup(&self, key: &CustomCallKey) -> Option<&CustomValue> {
        self.results.get(key)
    }

    pub fn request(&mut self, key: CustomCallKey) -> bool {
        if self.wanted.contains(&key) || self.results.contains_key(&key) {
            return true;
        }
        if self.wanted.len() >= MAX_PENDING_CUSTOM_CALLS {
            return false;
        }
        self.wanted.insert(key.clone());
        self.queue.push_back(key);
        true
    }

    pub fn defer(&mut self, cell: (usize, u32, u32)) {
        self.deferred.insert(cell);
    }

    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.queue.len()
    }

    #[must_use]
    pub fn in_flight_len(&self) -> usize {
        self.in_flight.len()
    }

    pub fn take_pending(&mut self) -> Vec<PendingCustomCall> {
        let mut out = Vec::with_capacity(self.queue.len());
        while let Some(key) = self.queue.pop_front() {
            let ticket = self.next_ticket;
            self.next_ticket += 1;
            self.in_flight.insert(ticket, key.clone());
            out.push(PendingCustomCall { ticket, key });
        }
        out
    }

    pub fn resolve(&mut self, ticket: u64, value: CustomValue) -> Option<(usize, u32, u32)> {
        let key = self.in_flight.remove(&ticket)?;
        self.wanted.remove(&key);
        let cell = key.cell;
        if self.results.len() >= MAX_CUSTOM_RESULTS
            && let Some(oldest) = self.order.pop_front()
        {
            self.results.remove(&oldest);
        }
        if self.results.insert(key.clone(), value).is_none() {
            self.order.push_back(key);
        }
        Some(cell)
    }

    pub fn take_deferred(&mut self) -> Vec<(usize, u32, u32)> {
        std::mem::take(&mut self.deferred).into_iter().collect()
    }

    pub fn clear_results(&mut self) {
        self.results.clear();
        self.order.clear();
        self.queue.clear();
        self.wanted.clear();
        self.in_flight.clear();
        self.deferred.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str) -> CustomFunctionSpec {
        CustomFunctionSpec {
            name: name.to_owned(),
            version: "v1".to_owned(),
            min_args: 1,
            max_args: 1,
            volatile: false,
            description: String::new(),
            params: Vec::new(),
            returns: "number".to_owned(),
        }
    }

    fn key(n: f64) -> CustomCallKey {
        CustomCallKey {
            name: "DOUBLE".to_owned(),
            version: "v1".to_owned(),
            cell: (0, 0, 0),
            address: "Sheet1!A1".to_owned(),
            args: vec![CustomValue::Number(n)],
            arg_addresses: vec![None],
            epoch: None,
        }
    }

    #[test]
    fn names_are_upper_cased_and_checked() {
        let mut rt = CustomFunctionRuntime::default();
        rt.register(vec![spec("double")]).unwrap();
        assert!(rt.spec("DOUBLE").is_some());
        assert!(rt.register(vec![spec("1BAD")]).is_err());
        assert!(rt.register(vec![spec("A"), spec("a")]).is_err());
        assert!(rt.spec("DOUBLE").is_some());
    }

    #[test]
    fn a_call_is_wanted_once_and_answered_by_ticket() {
        let mut rt = CustomFunctionRuntime::default();
        assert!(rt.request(key(1.0)));
        assert!(rt.request(key(1.0)));
        let taken = rt.take_pending();
        assert_eq!(taken.len(), 1);
        assert!(rt.take_pending().is_empty());
        assert_eq!(
            rt.resolve(taken[0].ticket, CustomValue::Number(2.0)),
            Some((0, 0, 0))
        );
        assert_eq!(rt.lookup(&key(1.0)), Some(&CustomValue::Number(2.0)));
        assert_eq!(
            rt.lookup(&key(-0.0)),
            None,
            "a different argument is a different call"
        );
        assert_eq!(rt.lookup(&key(0.0)), rt.lookup(&key(-0.0)));
        assert_eq!(
            rt.resolve(taken[0].ticket, CustomValue::Number(3.0)),
            None,
            "a ticket answers once"
        );
    }

    #[test]
    fn the_queue_is_bounded() {
        let mut rt = CustomFunctionRuntime::default();
        for i in 0..MAX_PENDING_CUSTOM_CALLS {
            assert!(rt.request(key(i as f64)));
        }
        assert!(!rt.request(key(-1.0)));
    }

    #[test]
    fn re_registering_forgets_answers_and_tickets() {
        let mut rt = CustomFunctionRuntime::default();
        rt.register(vec![spec("DOUBLE")]).unwrap();
        rt.request(key(1.0));
        let t = rt.take_pending()[0].ticket;
        rt.register(vec![spec("DOUBLE")]).unwrap();
        assert_eq!(rt.resolve(t, CustomValue::Number(2.0)), None);
    }

    #[test]
    fn runtimes_are_told_apart_and_never_differ_as_document_content() {
        let a = CustomFunctionRuntime::default();
        let b = CustomFunctionRuntime::default();
        assert_ne!(a.instance(), b.instance());
        assert_eq!(a, b);
    }
}
