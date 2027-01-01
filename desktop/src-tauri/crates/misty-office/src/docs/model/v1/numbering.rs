use super::{
    AbstractNumbering, AbstractNumberingId, DefinitionMap, NumberingInstance, NumberingInstanceId,
    NumberingLevel, NumberingRef, Style, StyleId,
};

const MAX_NUM_STYLE_LINK_HOPS: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct NumberingResolver<'a> {
    styles: &'a DefinitionMap<StyleId, Style>,
    instances: &'a DefinitionMap<NumberingInstanceId, NumberingInstance>,
    abstracts: &'a DefinitionMap<AbstractNumberingId, AbstractNumbering>,
}

impl<'a> NumberingResolver<'a> {
    #[must_use]
    pub fn new(
        styles: &'a DefinitionMap<StyleId, Style>,
        instances: &'a DefinitionMap<NumberingInstanceId, NumberingInstance>,
        abstracts: &'a DefinitionMap<AbstractNumberingId, AbstractNumbering>,
    ) -> Self {
        Self {
            styles,
            instances,
            abstracts,
        }
    }

    #[must_use]
    pub fn instance(&self, instance: NumberingInstanceId) -> Option<&'a NumberingInstance> {
        self.instances.get(&instance)
    }

    #[must_use]
    pub fn effective_abstract(&self, abstract_num: &'a AbstractNumbering) -> &'a AbstractNumbering {
        let mut current = abstract_num;
        for _ in 0..MAX_NUM_STYLE_LINK_HOPS {
            let Some(style_id) = current.num_style_link else {
                break;
            };
            let Some(style) = self.styles.get(&style_id) else {
                break;
            };
            let Some(reference) = style.paragraph.as_ref().and_then(|p| p.numbering) else {
                break;
            };
            let Some(instance) = self.instances.get(&reference.instance) else {
                break;
            };
            let Some(next) = self.abstracts.get(&instance.abstract_ref) else {
                break;
            };
            if std::ptr::eq(next, current) {
                break;
            }
            current = next;
        }
        current
    }

    #[must_use]
    pub fn level(&self, reference: NumberingRef) -> Option<&'a NumberingLevel> {
        let instance = self.instances.get(&reference.instance)?;
        let declared = self.abstracts.get(&instance.abstract_ref)?;
        self.level_of(instance, declared, reference.level)
    }

    #[must_use]
    pub fn level_of(
        &self,
        instance: &'a NumberingInstance,
        declared: &'a AbstractNumbering,
        level: u8,
    ) -> Option<&'a NumberingLevel> {
        if let Some(definition) = instance
            .overrides
            .iter()
            .find(|over| over.level == level)
            .and_then(|over| over.definition.as_ref())
        {
            return Some(definition);
        }
        self.effective_abstract(declared)
            .levels
            .iter()
            .find(|candidate| candidate.level == level)
    }
}
