use crate::docs::model::v1::{BorderEdge, EmphasisMark, Ligatures, RunProperties};
use serde::{Deserialize, Deserializer, Serialize};

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CharacterFormatDelta {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub all_caps: Option<Option<bool>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub small_caps: Option<Option<bool>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub double_strike: Option<Option<bool>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub outline: Option<Option<bool>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub shadow: Option<Option<bool>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub emboss: Option<Option<bool>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub imprint: Option<Option<bool>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub emphasis: Option<Option<EmphasisMark>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub border: Option<Option<BorderEdge>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub character_spacing_twips: Option<Option<i32>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub character_scale_percent: Option<Option<u16>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub position_half_points: Option<Option<i32>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub kerning_half_points: Option<Option<u32>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub ligatures: Option<Option<Ligatures>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub language: Option<Option<String>>,
}
impl CharacterFormatDelta {
    pub fn apply_to(&self, props: &mut RunProperties) {
        if let Some(value) = &self.all_caps {
            props.all_caps = *value;
        }
        if let Some(value) = &self.small_caps {
            props.small_caps = *value;
        }
        if let Some(value) = &self.double_strike {
            props.double_strike = *value;
        }
        if let Some(value) = &self.outline {
            props.outline = *value;
        }
        if let Some(value) = &self.shadow {
            props.shadow = *value;
        }
        if let Some(value) = &self.emboss {
            props.emboss = *value;
        }
        if let Some(value) = &self.imprint {
            props.imprint = *value;
        }
        if let Some(value) = &self.emphasis {
            props.emphasis = *value;
        }
        if let Some(value) = &self.border {
            props.border = value.clone();
        }
        if let Some(value) = &self.character_spacing_twips {
            props.character_spacing_twips = *value;
        }
        if let Some(value) = &self.character_scale_percent {
            props.character_scale_percent = *value;
        }
        if let Some(value) = &self.position_half_points {
            props.position_half_points = *value;
        }
        if let Some(value) = &self.kerning_half_points {
            props.kerning_half_points = *value;
        }
        if let Some(value) = &self.ligatures {
            props.ligatures = *value;
        }
        if let Some(value) = &self.language {
            let mut language = props.language.take().unwrap_or_default();
            language.value.clone_from(value);
            props.language = (!language.is_empty()).then_some(language);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absent_null_and_false_are_distinct_and_other_properties_survive() {
        let mut props = RunProperties {
            bold: Some(true),
            all_caps: Some(true),
            shadow: Some(true),
            ..Default::default()
        };
        let patch: CharacterFormatDelta =
            serde_json::from_str(r#"{"allCaps":null,"shadow":false,"characterSpacingTwips":30}"#)
                .unwrap();
        patch.apply_to(&mut props);
        assert_eq!(props.all_caps, None);
        assert_eq!(props.shadow, Some(false));
        assert_eq!(props.bold, Some(true));
        assert_eq!(props.character_spacing_twips, Some(30));
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            serde_json::json!({"allCaps":null,"shadow":false,"characterSpacingTwips":30})
        );
        assert!(serde_json::from_str::<CharacterFormatDelta>(r#"{"unknown":true}"#).is_err());
    }
}
