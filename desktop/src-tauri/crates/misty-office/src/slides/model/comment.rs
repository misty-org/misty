use crate::slides::model::color::xml_enum;
use crate::slides::model::presentation::{Percentage, Point};
use crate::slides::model::properties::Lexical;
use crate::slides::model::text::{TextBody, Written};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime(String);

impl DateTime {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn digits(s: &str, n: usize) -> Option<&str> {
    let head = s.get(..n)?;
    head.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| s.get(n..))
        .flatten()
}

fn expect(s: &str, c: char) -> Option<&str> {
    s.strip_prefix(c)
}

impl Lexical for DateTime {
    fn parse_lexical(s: &str) -> Option<Self> {
        let t = crate::slides::model::properties::trim_xml(s);
        let rest = t.strip_prefix('-').unwrap_or(t);
        let rest = expect(digits(rest, 4)?, '-')?;
        let rest = expect(digits(rest, 2)?, '-')?;
        let rest = expect(digits(rest, 2)?, 'T')?;
        let rest = expect(digits(rest, 2)?, ':')?;
        let rest = expect(digits(rest, 2)?, ':')?;
        let mut rest = digits(rest, 2)?;
        if let Some(fraction) = rest.strip_prefix('.') {
            let len = fraction.bytes().take_while(u8::is_ascii_digit).count();
            if len == 0 {
                return None;
            }
            rest = fraction.get(len..)?;
        }
        let zoned = match rest.as_bytes().first() {
            None => true,
            Some(b'Z') => rest.len() == 1,
            Some(b'+' | b'-') => rest.get(1..).is_some_and(|z| {
                digits(z, 2)
                    .and_then(|z| expect(z, ':'))
                    .and_then(|z| digits(z, 2))
                    .is_some_and(str::is_empty)
            }),
            Some(_) => false,
        };
        zoned.then(|| Self(t.to_owned()))
    }

    fn to_lexical(&self) -> String {
        self.0.clone()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentAuthorList {
    pub authors: Vec<CommentAuthor>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentAuthor {
    pub id: Option<u32>,
    pub name: Option<String>,
    pub initials: Option<String>,
    pub last_idx: Option<u32>,
    pub clr_idx: Option<u32>,
    pub presence: Option<PresenceInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresenceInfo {
    pub user_id: Option<String>,
    pub provider_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentList {
    pub comments: Vec<Comment>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comment {
    pub author_id: Option<u32>,
    pub dt: Option<DateTime>,
    pub idx: Option<u32>,
    pub pos: Option<Point>,
    pub text: Option<String>,
    pub threading: Option<CommentThreading>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentThreading {
    pub time_zone_bias: Option<i32>,
    pub parent: Option<ParentComment>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParentComment {
    pub author_id: Option<u32>,
    pub idx: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthorList {
    pub authors: Vec<Author>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Author {
    pub id: Option<String>,
    pub name: Option<String>,
    pub initials: Option<String>,
    pub user_id: Option<String>,
    pub provider_id: Option<String>,
}

xml_enum! {
    CommentStatus {
        Active = "active",
        Resolved = "resolved",
        Closed = "closed",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadedCommentList {
    pub comments: Vec<ThreadedComment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentAnchor {
    Slide(Vec<Moniker>),
    Drawing(Vec<Moniker>),
    Text(Vec<Moniker>),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moniker {
    pub kind: String,
    pub attributes: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadedComment {
    pub anchor: Option<CommentAnchor>,
    pub pos: Option<Point>,
    pub reply_lst: Option<Vec<CommentReply>>,
    pub tx_body: Option<TextBody>,
    pub id: Option<String>,
    pub author_id: Option<String>,
    pub status: Option<CommentStatus>,
    pub created: Option<DateTime>,
    pub start_date: Option<DateTime>,
    pub due_date: Option<DateTime>,
    pub assigned_to: Option<Vec<String>>,
    pub complete: Option<Written<Percentage>>,
    pub title: Option<String>,
    pub reactions: Option<Reactions>,
    pub task: Option<TaskDetails>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentReply {
    pub tx_body: Option<TextBody>,
    pub id: Option<String>,
    pub author_id: Option<String>,
    pub status: Option<CommentStatus>,
    pub created: Option<DateTime>,
    pub reactions: Option<Reactions>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reactions {
    pub rxn: Vec<Reaction>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reaction {
    pub reaction_type: Option<String>,
    pub instance: Vec<ReactionInstance>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReactionInstance {
    pub time: Option<DateTime>,
    pub author_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskDetails {
    pub history: Option<TaskHistory>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskHistory {
    pub event: Vec<TaskHistoryEvent>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskHistoryEvent {
    pub atrbtn: Option<String>,
    pub anchr: Option<String>,
    pub action: Option<TaskAction>,
    pub time: Option<DateTime>,
    pub id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskAction {
    Assign(Option<String>),
    Add,
    Title(Option<String>),
    Date {
        st_dt: Option<DateTime>,
        end_dt: Option<DateTime>,
    },
    PercentComplete(Option<Written<Percentage>>),
    UnassignAll,
    Undo(Option<String>),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideComments<T> {
    pub part: String,
    pub slide_part: String,
    pub list: T,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckComments {
    pub comment_authors: Option<CommentAuthorList>,
    pub authors: Option<AuthorList>,
    pub legacy: Vec<SlideComments<CommentList>>,
    pub threaded: Vec<SlideComments<ThreadedCommentList>>,
    pub set_aside: Vec<String>,
}
