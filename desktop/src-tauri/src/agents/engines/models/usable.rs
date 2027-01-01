#[cfg(test)]
pub(crate) use misty_agents::starts::models::usable::*;

#[cfg(test)]
mod tests {
    use super::fallback;

    #[test]
    fn a_configured_model_the_engine_doesnt_list_gives_way_to_its_first() {
        let listed = ["gpt-6-luna".to_string(), "gpt-5.6-terra".to_string()];
        assert_eq!(
            fallback(Some("gpt-6.1-sol"), &listed).as_deref(),
            Some("gpt-6-luna")
        );
        assert_eq!(fallback(Some("gpt-5.6-terra"), &listed), None);
        assert_eq!(fallback(None, &listed), None);
        assert_eq!(fallback(Some("gpt-6.1-sol"), &[]), None);
    }
}

#[cfg(test)]
#[path = "usable_tests.rs"]
mod settle_tests;
