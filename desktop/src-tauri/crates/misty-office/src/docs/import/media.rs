use std::collections::BTreeMap;

use crate::docs::model::IdGenerator;
use crate::docs::model::v1::{DefinitionMap, MediaId, MediaReference};

use crate::docs::import::error::ImportError;
use crate::docs::import::report::Reporter;

#[derive(Clone)]
pub(crate) struct MediaSource {
    pub relationship_id: String,
    pub media_type: String,
    pub part_name: String,
}

pub(crate) fn build_into(
    sources: &[MediaSource],
    media: &mut DefinitionMap<MediaId, MediaReference>,
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
) -> Result<BTreeMap<String, MediaId>, ImportError> {
    let mut index = BTreeMap::new();
    for source in sources {
        if !in_domain(&source.relationship_id, 255)
            || !in_domain(&source.media_type, 255)
            || !in_domain(&source.part_name, 1_024)
        {
            reporter.report(b"image");
            continue;
        }
        let id = MediaId::new(
            ids.next_id()
                .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })?,
        );
        media.insert(
            id,
            MediaReference {
                relationship_id: source.relationship_id.clone(),
                media_type: source.media_type.clone(),
                part_name: source.part_name.clone(),
            },
        );
        index.insert(source.relationship_id.clone(), id);
    }
    Ok(index)
}

fn in_domain(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max
}
