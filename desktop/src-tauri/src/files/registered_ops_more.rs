//! Files' operations on what is in a file: comparing and merging text, looking inside archives, and
//! making a file from what was copied. Also what to ask before items go back from the Trash.
use super::super::archive_look::ArchiveLook;
use super::super::text_file::TextFile;
use super::super::trash::PutBackDoubt;
use super::super::{archive_look, compress, paste_new, text_file, trash};
use super::*;

op!(
    ReadText,
    "files.read_text",
    Query,
    PathInput,
    TextFile,
    |input, cx| text_file::read(&asked_path(&input.path)?)
);

#[derive(Deserialize, ts_rs::TS)]
pub struct SaveTextInput {
    path: String,
    text: String,
    stamp: String,
}

op!(
    SaveText,
    "files.save_text",
    Action,
    SaveTextInput,
    TextFile,
    |input, cx| text_file::save(&asked_path(&input.path)?, &input.text, &input.stamp)
);

#[derive(Deserialize, ts_rs::TS)]
pub struct SaveTextAsInput {
    dir: String,
    name: String,
    text: String,
    like: String,
}

op!(
    SaveTextAs,
    "files.save_text_as",
    Action,
    SaveTextAsInput,
    FileEntry,
    |input, cx| {
        text_file::save_new(
            cx.caller.window(),
            &asked_path(&input.dir)?,
            &input.name,
            &input.text,
            &asked_path(&input.like)?,
        )
    }
);

op!(
    LookInside,
    "files.look_inside",
    Query,
    PathInput,
    ArchiveLook,
    |input, cx| {
        let archive = asked_path(&input.path)?;
        tracked(cx, "Looking inside", move |op| {
            archive_look::look(&archive, &op.stop())
        })
    }
);

#[derive(Deserialize, ts_rs::TS)]
pub struct HeadInsideInput {
    path: String,
    item: String,
    #[ts(type = "number")]
    limit: u64,
}

op!(
    HeadInside,
    "files.head_inside",
    Query,
    HeadInsideInput,
    FileHead,
    |input, cx| archive_look::head(&asked_path(&input.path)?, &input.item, input.limit)
);

#[derive(Deserialize, ts_rs::TS)]
pub struct ExtractSomeInput {
    path: String,
    items: Vec<String>,
}

op!(
    ExtractSome,
    "files.extract_some",
    Action,
    ExtractSomeInput,
    String,
    |input, cx| {
        let archive = asked_path(&input.path)?;
        tracked(cx, "Extracting", move |op| {
            let window = op.window().to_owned();
            let (folder, left_out) = compress::extract_some(&window, &archive, &input.items, op)?;
            unpacked(&folder, left_out)
        })
    }
);

op!(
    PERSON_AND_PEER,
    PutBackDoubts,
    "files.put_back_doubts",
    Query,
    IdsInput,
    Vec<PutBackDoubt>,
    |input, cx| Ok(trash::doubts(&input.ids))
);

op!(
    PasteNew,
    "files.paste_new",
    Action,
    DirInput,
    String,
    |input, cx| paste_new::paste(cx.caller.window(), &asked_path(&input.dir)?)
);
