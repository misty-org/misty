pub(super) fn fold_scalar<T: PartialEq>(first: &mut Option<T>, later: Option<T>) -> bool {
    match (first.as_ref(), later) {
        (_, None) => false,
        (None, later) => {
            *first = later;
            false
        }
        (Some(current), Some(later)) => *current != later,
    }
}

pub(super) fn fold_name(first: &mut Option<String>, later: Option<String>) -> bool {
    match (first.as_ref(), later) {
        (_, None) => false,
        (None, later) => {
            *first = later;
            false
        }
        (Some(current), Some(later)) => !current.eq_ignore_ascii_case(&later),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scalar_fills_a_gap_agrees_or_disagrees() {
        let mut priority = None;
        assert!(!fold_scalar(&mut priority, Some(9)));
        assert_eq!(priority, Some(9));
        assert!(!fold_scalar(&mut priority, Some(9)));
        assert!(fold_scalar(&mut priority, Some(10)));
        assert_eq!(priority, Some(9), "the first stands");
    }

    #[test]
    fn style_names_fold_without_ascii_case() {
        let mut name = Some("normal".to_owned());
        assert!(!fold_name(&mut name, Some("Normal".to_owned())));
        assert!(fold_name(&mut name, Some("Normal Table".to_owned())));
    }
}
