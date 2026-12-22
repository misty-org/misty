// The prompt library behind the composer's `!` menu and Settings › Tools › Prompts. Each prompt is
// a Markdown file whose optional `---` front matter carries `description` and `argument-hint`; the
// file stem is the prompt's name, and its absolute path is the key the window sends back to edit,
// move or delete it. Folder prompts live in the linked folder at `.misty/prompts/*.md`, global ones
// in `~/.misty/engine-config/prompts/*.md`. Nothing here leaves the computer.
//
// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.









#[cfg(test)]
mod tests {
    #![allow(clippy::disallowed_methods, clippy::disallowed_types)]
use crate::engines::catalog::parse_meta_line;




    #[test]
    fn meta_lines_strip_quotes_and_accept_hint_spellings() {
        let mut description = None;
        let mut hint = None;
        parse_meta_line("description: 'Quoted'", &mut description, &mut hint);
        parse_meta_line("argument_hint: <file>", &mut description, &mut hint);
        assert_eq!(description.as_deref(), Some("Quoted"));
        assert_eq!(hint.as_deref(), Some("<file>"));
        parse_meta_line("description: \"\"", &mut description, &mut hint);
        assert_eq!(
            description.as_deref(),
            Some("Quoted"),
            "an empty value keeps the old one"
        );
    }

}
