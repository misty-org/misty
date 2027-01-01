mod bookkeeping;
mod clone;
mod draft;
mod error;
mod format;
mod insert;
mod names;
mod notes;
mod ops;
mod plan;
mod preflight;
mod saveas;
mod shapes;
mod structure;
mod view;
mod zipcheck;

pub use bookkeeping::HostInputs;
pub use draft::{Disposition, Draft, ReportEntry, WriterOutcome};
pub use error::WriterError;
pub use notes::{new_notes_part, new_slide_part};
pub use ops::{MediaBytes, NewShape, Op, SlideRef};
pub use plan::{SavePlan, WriterLimits};
pub use preflight::{Preflight, Violation};
pub use saveas::{FileFormat, SaveAsCell, save_as, save_as_cell};
pub use zipcheck::check_zip;

pub(crate) use draft::read_relationships;
pub(crate) use names::{next_rel_id, target_for};
