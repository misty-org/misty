//! The TypeScript the Files page uses for these operations, made from the Rust types, so the two
//! can't drift apart.
use ts_rs::TS;

use super::more::*;
use super::*;
use crate::files::{
    archive_look::{ArchiveItem, ArchiveLook},
    arrange::Move,
    entry::{FileKind, FinderTag},
    info::Dimensions,
    power::{At, CompareState, DateFrom, Dating, Letters, Numbering, Steps, Typed},
    text_file::TextFile,
    trash::{Doubt, PutBackDoubt},
};

const OPS: &[(&str, &str, &str)] = &[
    ("files.list", "ListInput", "Listing"),
    ("files.info", "PathInput", "FileInfo"),
    ("files.read_head", "HeadInput", "FileHead"),
    ("files.create_folder", "MakeInput", "FileEntry"),
    ("files.create_file", "MakeInput", "FileEntry"),
    ("files.rename", "RenameInput", "FileEntry"),
    ("files.duplicate", "PathsInput", "Array<string>"),
    ("files.conflicts", "ConflictsInput", "Array<Conflict>"),
    ("files.checksum", "PathInput", "string"),
    ("files.make_link", "PathInput", "string"),
    (
        "files.rename_preview",
        "RenameManyInput",
        "Array<RenamePreview>",
    ),
    ("files.rename_many", "RenameManyInput", "TransferResult"),
    ("files.set_tags", "TagsInput", "null"),
    ("files.tagged", "NameInput", "Array<FileEntry>"),
    ("files.trash", "PathsInput", "Array<TrashedItem>"),
    ("files.trashed", "NoInput", "Array<TrashedItem>"),
    ("files.put_back", "IdsInput", "TransferResult"),
    ("files.delete_trashed", "IdsInput", "Array<Failure>"),
    ("files.starred", "NoInput", "Array<FileEntry>"),
    ("files.star", "StarInput", "null"),
    ("files.recent", "NoInput", "Array<FileEntry>"),
    ("files.note_recent", "PathInput", "null"),
    ("files.folder_size", "PathInput", "FolderSize"),
    ("files.duplicates", "DirInput", "Array<DuplicateGroup>"),
    ("files.compare", "CompareInput", "Array<CompareRow>"),
    ("files.delete_now", "PathsInput", "Deleted"),
    ("files.extract", "PathInput", "string"),
    ("files.compress", "PathsInput", "string"),
    ("files.free_space", "PathInput", "FreeSpace"),
    ("files.undo_state", "NoInput", "UndoState"),
    ("files.undo", "NoInput", "UndoState"),
    ("files.redo", "NoInput", "UndoState"),
    ("files.media", "PathInput", "Media | null"),
    ("files.organize_plan", "OrganizeInput", "Plan"),
    ("files.flatten_plan", "DirInput", "Plan"),
    ("files.merge_plan", "MergeInput", "Plan"),
    ("files.set_attributes", "AttributesInput", "FileEntry"),
    ("files.size_tree", "PathInput", "Array<SizePart>"),
    ("files.collection", "CollectionInput", "Array<FileEntry>"),
    ("files.speed_test", "PathInput", "Speed"),
    ("files.read_text", "PathInput", "TextFile"),
    ("files.save_text", "SaveTextInput", "TextFile"),
    ("files.save_text_as", "SaveTextAsInput", "FileEntry"),
    ("files.look_inside", "PathInput", "ArchiveLook"),
    ("files.head_inside", "HeadInsideInput", "FileHead"),
    ("files.extract_some", "ExtractSomeInput", "string"),
    ("files.put_back_doubts", "IdsInput", "Array<PutBackDoubt>"),
    ("files.paste_new", "DirInput", "string"),
];

fn spread(decl: &str) -> String {
    let (Some(open), Some(close)) = (decl.find("= {"), decl.rfind('}')) else {
        return decl.to_owned();
    };
    let inner = &decl[open + 3..close];
    let fields: Vec<&str> = inner
        .split(", ")
        .map(|field| field.trim().trim_end_matches(','))
        .filter(|field| !field.is_empty())
        .collect();
    let mut out = format!("{}= {{\n", &decl[..open]);
    for field in fields {
        out.push_str(&format!("  {field},\n"));
    }
    out.push_str("};");
    out
}

fn typescript() -> String {
    let mut out = String::from(
        "// Made from the Rust types by `cargo test registered_ops`; don't edit by hand.\n\nimport type { Media } from \"./sources\";\n\n",
    );
    for decl in [
        FinderTag::decl(),
        FileKind::decl(),
        FileEntry::decl(),
        Dimensions::decl(),
        FileInfo::decl(),
        FileHead::decl(),
        Listing::decl(),
        ListInput::decl(),
        PathInput::decl(),
        HeadInput::decl(),
        MakeInput::decl(),
        RenameInput::decl(),
        PathsInput::decl(),
        Conflict::decl(),
        Failure::decl(),
        TransferResult::decl(),
        Deleted::decl(),
        TrashedItem::decl(),
        At::decl(),
        Letters::decl(),
        DateFrom::decl(),
        Numbering::decl(),
        Dating::decl(),
        Steps::decl(),
        Typed::decl(),
        RenameRule::decl(),
        RenamePreview::decl(),
        NoInput::decl(),
        IdsInput::decl(),
        ConflictsInput::decl(),
        RenameManyInput::decl(),
        TagsInput::decl(),
        NameInput::decl(),
        StarInput::decl(),
        FolderSize::decl(),
        DuplicateGroup::decl(),
        CompareState::decl(),
        CompareRow::decl(),
        DirInput::decl(),
        CompareInput::decl(),
        FreeSpace::decl(),
        UndoState::decl(),
        Move::decl(),
        Plan::decl(),
        OrganizeBy::decl(),
        Period::decl(),
        MergePolicy::decl(),
        OrganizeInput::decl(),
        MergeInput::decl(),
        AttributesInput::decl(),
        SizePart::decl(),
        CollectionInput::decl(),
        Speed::decl(),
        TextFile::decl(),
        SaveTextInput::decl(),
        SaveTextAsInput::decl(),
        ArchiveItem::decl(),
        ArchiveLook::decl(),
        HeadInsideInput::decl(),
        ExtractSomeInput::decl(),
        Doubt::decl(),
        PutBackDoubt::decl(),
    ] {
        out.push_str("// prettier-ignore\nexport ");
        out.push_str(&spread(&decl));
        out.push('\n');
    }
    out.push_str("\n// prettier-ignore\nexport type FileOps = {\n");
    for (name, input, output) in OPS {
        out.push_str(&format!(
            "  \"{name}\": {{ input: {input}; output: {output} }};\n"
        ));
    }
    out.push_str("};\n");
    out
}

#[test]
#[allow(clippy::disallowed_methods)]
fn the_generated_typescript_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../src/features/files/access/api/ops.ts");
    let made = typescript();
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    if kept != made {
        std::fs::write(&path, &made).expect("write ops.ts");
        panic!("src/features/files/access/api/ops.ts was out of date and has been written again; review and commit it");
    }
}

#[test]
fn every_op_in_the_list_is_registered() {
    for (name, _, _) in OPS {
        let served = misty_core::files::ops::listed()
            .iter()
            .any(|op| op.name == *name && op.callers.person);
        assert!(served, "{name}");
    }
}
