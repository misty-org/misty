#[derive(Clone, Debug, PartialEq, Eq)]
enum Consumer {
    Code {
        field: String,
        path: String,
        symbol: String,
    },
    Unconsumed {
        field: String,
    },
    PreservationOnly,
}

fn backticked(cell: &str, from: usize) -> Option<(String, usize)> {
    let open = cell[from..].find('`')? + from + 1;
    let close = cell[open..].find('`')? + open;
    Some((cell[open..close].to_owned(), close + 1))
}

fn parse_consumer(cell: &str) -> Option<Consumer> {
    let cell = cell.trim();
    if cell.is_empty() {
        return None;
    }
    if let Some(rest) = cell.strip_prefix("preservation-only") {
        return rest
            .trim_start_matches(':')
            .trim()
            .is_empty()
            .eq(&false)
            .then_some(Consumer::PreservationOnly);
    }
    if let Some(rest) = cell.strip_prefix("unconsumed") {
        let (field, after) = backticked(rest, 0)?;
        let cites_a_row = rest[after..]
            .split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'))
            .any(|token| {
                token.len() >= 5
                    && token.contains('-')
                    && token.starts_with(|c: char| c.is_ascii_uppercase())
            });
        return cites_a_row.then_some(Consumer::Unconsumed { field });
    }
    let (field, after_field) = backticked(cell, 0)?;
    let arrow = cell[after_field..].find('→')? + after_field;
    let (path, after_path) = backticked(cell, arrow)?;
    let hash = cell[after_path..].find('#')? + after_path;
    let (symbol, _) = backticked(cell, hash)?;
    Some(Consumer::Code {
        field,
        path,
        symbol,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_consumer_claim_parses_into_its_three_parts() {
        let parsed = parse_consumer("`lvl_restart` → `src/docs/layout/numbering.rs`#`fn resolve`");
        assert_eq!(
            parsed,
            Some(Consumer::Code {
                field: "lvl_restart".to_owned(),
                path: "src/docs/layout/numbering.rs".to_owned(),
                symbol: "fn resolve".to_owned(),
            })
        );
    }

    #[test]
    fn an_unconsumed_row_must_cite_a_tracker_row() {
        assert_eq!(
            parse_consumer("unconsumed `no_proof` (ROW-P-04) — no spell checker exists"),
            Some(Consumer::Unconsumed {
                field: "no_proof".to_owned()
            })
        );
        assert_eq!(parse_consumer("unconsumed `no_proof`"), None);
        assert_eq!(parse_consumer("unconsumed (ROW-P-04)"), None);
    }

    #[test]
    fn preservation_only_must_say_why() {
        assert_eq!(
            parse_consumer("preservation-only: legacy CJK ruby, retained verbatim"),
            Some(Consumer::PreservationOnly)
        );
        assert_eq!(parse_consumer("preservation-only"), None);
        assert_eq!(parse_consumer("preservation-only:"), None);
    }

    #[test]
    fn hand_waving_is_not_a_declaration() {
        for cell in [
            "",
            "yes",
            "consumed by layout",
            "`lvl_restart`",
            "`lvl_restart` → layout",
            "`lvl_restart` → `src/docs/layout/numbering.rs`",
        ] {
            assert_eq!(parse_consumer(cell), None, "{cell:?} should not parse");
        }
    }
}
