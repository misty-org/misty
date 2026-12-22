#![allow(unexpected_cfgs)]
use crate::browser::*;

mod close;
pub(in crate::browser) use close::forget_close_handler;

