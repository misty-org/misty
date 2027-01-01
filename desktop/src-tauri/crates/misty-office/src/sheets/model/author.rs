use core::num::NonZeroU32;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct AuthorId(pub NonZeroU32);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Author {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct AuthorTable {
    authors: Vec<Author>,
}

impl AuthorTable {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            authors: Vec::new(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.authors.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.authors.len()
    }

    #[must_use]
    pub fn get(&self, id: AuthorId) -> Option<&Author> {
        self.authors.get(id.0.get() as usize - 1)
    }

    pub fn intern(&mut self, author: Author) -> AuthorId {
        let found = if author.id.is_empty() {
            self.authors
                .iter()
                .position(|a| a.id.is_empty() && a.name == author.name)
        } else {
            self.authors.iter().position(|a| a.id == author.id)
        };
        if let Some(at) = found {
            if self.authors[at].name != author.name {
                self.authors[at].name = author.name;
            }
            return AuthorId(NonZeroU32::new(at as u32 + 1).expect("index + 1 is never zero"));
        }
        self.authors.push(author);
        AuthorId(NonZeroU32::new(self.authors.len() as u32).expect("a pushed table is never empty"))
    }

    pub fn iter(&self) -> impl Iterator<Item = (AuthorId, &Author)> {
        self.authors.iter().enumerate().map(|(i, a)| {
            (
                AuthorId(NonZeroU32::new(i as u32 + 1).expect("index + 1 is never zero")),
                a,
            )
        })
    }
}
