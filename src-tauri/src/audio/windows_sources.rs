



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_readable_application_names_from_audio_sessions() {
        assert_eq!(
            application_name("", r"C:\Program Files\Video\player.exe%b{session}", 42),
            "player"
        );
        assert_eq!(application_name("Browser", "ignored", 42), "Browser");
        assert_eq!(application_name("", "", 42), "Application 42");
    }
}
