#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
//! The storage providers against stand-ins on this computer. None of these speaks to a real
//! service, so they show that Misty asks for the right things and refuses the wrong ones, not that
//! a service agrees.
mod drives;
mod fake;
mod listing;
mod moves;
mod s3;
mod webdav;
