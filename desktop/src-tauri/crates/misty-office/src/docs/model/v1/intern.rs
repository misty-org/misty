use std::cell::RefCell;
use std::fmt;
use std::ops::Deref;
use std::ops::DerefMut;
use std::sync::Arc;
use std::sync::OnceLock;

use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;

pub const RECENT_ENTRIES: usize = 8;

pub trait Shareable: Clone + Default + PartialEq + Sized + 'static {
    fn shared_default() -> &'static Arc<Self>;

    fn with_recent<R>(action: impl FnOnce(&mut Vec<Arc<Self>>) -> R) -> R;
}

pub struct Shared<T: Shareable>(Arc<T>);

impl<T: Shareable> Shared<T> {
    #[must_use]
    pub fn new(value: T) -> Self {
        let default_entry = T::shared_default();
        if value == **default_entry {
            return Self(Arc::clone(default_entry));
        }
        T::with_recent(|recent| {
            if let Some(entry) = recent.iter().find(|entry| ***entry == value) {
                return Self(Arc::clone(entry));
            }
            let entry = Arc::new(value);
            if recent.len() == RECENT_ENTRIES {
                recent.remove(0);
            }
            recent.push(Arc::clone(&entry));
            Self(entry)
        })
    }

    #[must_use]
    pub fn get(&self) -> &T {
        &self.0
    }

    pub fn make_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }

    #[must_use]
    pub fn into_inner(self) -> T {
        Arc::try_unwrap(self.0).unwrap_or_else(|entry| (*entry).clone())
    }

    #[must_use]
    pub fn shares_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    #[must_use]
    pub fn share_count(&self) -> usize {
        Arc::strong_count(&self.0)
    }
}

impl<T: Shareable> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Shareable> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T: Shareable> Default for Shared<T> {
    fn default() -> Self {
        Self(Arc::clone(T::shared_default()))
    }
}

impl<T: Shareable> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Shareable + fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl<T: Shareable> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl<T: Shareable + Eq> Eq for Shared<T> {}

impl<T: Shareable> PartialEq<T> for Shared<T> {
    fn eq(&self, other: &T) -> bool {
        *self.0 == *other
    }
}

impl<T: Shareable> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: Shareable> AsRef<T> for Shared<T> {
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl<T: Shareable + Serialize> Serialize for Shared<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        T::serialize(&self.0, serializer)
    }
}

impl<'de, T: Shareable + Deserialize<'de>> Deserialize<'de> for Shared<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Self::new)
    }
}

macro_rules! shareable {
    ($type:ty, $default:ident, $recent:ident) => {
        impl $crate::docs::model::v1::Shareable for $type {
            fn shared_default() -> &'static ::std::sync::Arc<Self> {
                static $default: OnceLock<Arc<$type>> = OnceLock::new();
                $default.get_or_init(|| Arc::new(<$type>::default()))
            }

            fn with_recent<R>(action: impl FnOnce(&mut Vec<Arc<Self>>) -> R) -> R {
                thread_local! {
                    static $recent: RefCell<Vec<Arc<$type>>> = const { RefCell::new(Vec::new()) };
                }
                $recent.with(|recent| action(&mut recent.borrow_mut()))
            }
        }
    };
}

shareable!(
    super::ParagraphProperties,
    DEFAULT_PARAGRAPH_PROPERTIES,
    RECENT_PARAGRAPH_PROPERTIES
);
shareable!(
    super::RunProperties,
    DEFAULT_RUN_PROPERTIES,
    RECENT_RUN_PROPERTIES
);

pub type SharedParagraphProperties = Shared<super::ParagraphProperties>;

pub type SharedRunProperties = Shared<super::RunProperties>;
