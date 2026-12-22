// Copied from Herdr (https://github.com/herdrdev/herdr, src/pty/mod.rs, commit fc0f99a5),
// licensed under the Apache License, Version 2.0. Changed by Misty: its module paths, which sit under the host's terminal module. See NOTICE.

pub(crate) mod actor;
pub(crate) mod backend;
#[cfg(unix)]
pub(crate) mod fd;
