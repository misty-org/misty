//! One end of a transfer through the server, for the job that sends or receives it. A part is
//! asked for or sent again as often as it takes while the other device is still there, so a lost
//! connection costs one part. Whatever ends the transfer is kept here, because it passes through
//! the archive code as a plain read or write error.
use std::{
    cell::RefCell,
    future::Future,
    io::{self, Read, Write},
    time::{Duration, Instant},
};

use bytes::Bytes;
use jobs::{Interrupt, JobContext};
use tokio::runtime::Handle;

use super::work::leaving;
use crate::server_api::{Part, Parts, ServerError, MOST_IN_PART};

const LOOK_EVERY: Duration = Duration::from_millis(100);
const LONGEST_REST: Duration = Duration::from_secs(8);
const END_WAIT: Duration = Duration::from_secs(10);
/// A line that can't carry this much in the time the server gives a part is no use.
const LEAST_IN_PART: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ended {
    StoppedHere,
    StoppedThere,
    /// Misty here is quitting.
    Left,
    Failed(String),
}

pub(super) struct Link<'a> {
    parts: Parts,
    cx: &'a JobContext,
    /// How long to go on without a part getting through.
    quiet: Duration,
    ended: RefCell<Option<Ended>>,
}

/// The connection broke or the server was busy, so the same part may be tried again.
fn passing(error: &ServerError) -> bool {
    error.code == "offline"
        || error.code == "retry"
        || matches!(error.status, 408 | 429 | 500..=599)
}

/// These jobs can't rest halfway, so only a stop or a quit ends them.
pub(super) fn stopped_as(cx: &JobContext) -> Option<Ended> {
    if cx.interrupted() == Some(Interrupt::Cancel) {
        Some(Ended::StoppedHere)
    } else {
        leaving().then_some(Ended::Left)
    }
}

fn rest(tried: u32) -> Duration {
    Duration::from_millis(250 << tried.min(6)).min(LONGEST_REST)
}

impl<'a> Link<'a> {
    pub(super) fn new(parts: Parts, cx: &'a JobContext, quiet: Duration) -> Self {
        Self {
            parts,
            cx,
            quiet,
            ended: RefCell::new(None),
        }
    }

    pub(super) fn cx(&self) -> &'a JobContext {
        self.cx
    }

    pub(super) fn stopped(&self) -> bool {
        stopped_as(self.cx).is_some()
    }

    fn end_with(&self, ended: Ended) -> io::Error {
        self.ended.borrow_mut().get_or_insert(ended);
        // Not `Interrupted`, which readers and writers take for "try again".
        io::Error::other("The transfer ended.")
    }

    pub(super) fn fail(&self, why: impl Into<String>) -> io::Error {
        self.end_with(Ended::Failed(why.into()))
    }

    /// Why it ended, which is this end's own error if the transfer itself was fine.
    pub(super) fn why(&self, name: &str, error: &io::Error) -> Ended {
        if let Some(stopped) = stopped_as(self.cx) {
            return stopped;
        }
        self.ended
            .borrow()
            .clone()
            .unwrap_or_else(|| Ended::Failed(super::work::said(name, error)))
    }

    /// Waits for `work`, or until the person stops the job.
    fn wait<T>(&self, work: impl Future<Output = T>) -> io::Result<T> {
        Handle::current().block_on(async {
            tokio::pin!(work);
            loop {
                if let Some(stopped) = stopped_as(self.cx) {
                    return Err(self.end_with(stopped));
                }
                if let Ok(done) = tokio::time::timeout(LOOK_EVERY, &mut work).await {
                    return Ok(done);
                }
            }
        })
    }

    fn persist<T, F>(&self, ask: impl Fn() -> F) -> io::Result<T>
    where
        F: Future<Output = Result<T, ServerError>>,
    {
        let started = Instant::now();
        let mut tried = 0;
        loop {
            let error = match self.wait(ask())? {
                Ok(done) => return Ok(done),
                Err(error) => error,
            };
            if error.status == 410 {
                return Err(self.end_with(Ended::StoppedThere));
            }
            if error.status == 404 {
                return Err(self.fail("The copy took too long and ended. Try again."));
            }
            if error.status == 403 {
                return Err(self.fail("The server didn't let this device take part in the copy."));
            }
            if !passing(&error) {
                return Err(self.fail(error.message));
            }
            if started.elapsed() >= self.quiet {
                return Err(self.fail("The other device stopped answering. Try again."));
            }
            // A request that waited for the other device has already taken its time.
            if error.status != 408 {
                self.wait(tokio::time::sleep(rest(tried)))?;
                tried += 1;
            }
        }
    }

    /// False when the line was too slow for a part this large.
    fn put(&self, part: u32, bytes: &Bytes, hash: Option<&str>) -> io::Result<bool> {
        self.persist(|| {
            let sent = self.parts.put(part, bytes.clone(), hash);
            async move {
                match sent.await {
                    Err(error) if error.code == "too_slow" => Ok(false),
                    other => other.map(|()| true),
                }
            }
        })
    }

    fn get(&self, part: u32) -> io::Result<Part> {
        self.persist(|| self.parts.get(part))
    }

    /// Lets the server and the other device know that this end is done with it.
    pub(super) fn close(&self) {
        let _ = Handle::current().block_on(tokio::time::timeout(END_WAIT, self.parts.end()));
    }
}

/// Sends what is written to it in parts. One is held back until more comes, since the last says so.
pub(super) struct PartWriter<'a> {
    link: &'a Link<'a>,
    held: Vec<u8>,
    number: u32,
    /// How much the line carries in one part.
    most: usize,
    whole: blake3::Hasher,
}

impl<'a> PartWriter<'a> {
    pub(super) fn new(link: &'a Link<'a>) -> Self {
        Self {
            link,
            held: Vec::new(),
            number: 0,
            most: MOST_IN_PART,
            whole: blake3::Hasher::new(),
        }
    }

    /// Returns once the other device has all of `bytes`. A hash says that nothing comes after them.
    fn send(&mut self, bytes: Bytes, hash: Option<&str>) -> io::Result<()> {
        let mut left = bytes;
        loop {
            let piece = left.slice(..left.len().min(self.most));
            let ends = piece.len() == left.len();
            if self.link.put(self.number, &piece, hash.filter(|_| ends))? {
                self.number += 1;
                if ends {
                    return Ok(());
                }
                left = left.slice(piece.len()..);
            } else if piece.len() <= LEAST_IN_PART {
                return Err(self
                    .link
                    .fail("The connection is too slow for this. Try again later."));
            } else {
                self.most = (piece.len() / 2).max(LEAST_IN_PART);
            }
        }
    }

    /// The other device confirms the last part by ending the transfer, once it has everything.
    pub(super) fn finish(mut self) -> io::Result<()> {
        let held = std::mem::take(&mut self.held).into();
        let hash = self.whole.finalize().to_hex();
        self.send(held, Some(hash.as_str()))
    }
}

impl Write for PartWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        if self.held.len() == MOST_IN_PART {
            let full = std::mem::take(&mut self.held).into();
            self.send(full, None)?;
        }
        let taken = bytes.len().min(MOST_IN_PART - self.held.len());
        self.held.extend_from_slice(&bytes[..taken]);
        self.whole.update(&bytes[..taken]);
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Reads the parts as one stream. A part counts only once all of it is here.
pub(super) struct PartReader<'a> {
    link: &'a Link<'a>,
    part: Vec<u8>,
    at: usize,
    next: u32,
    whole: blake3::Hasher,
    hash: Option<String>,
}

/// An archive ends in a little padding. More than this after its end is no archive of Misty's.
const MOST_AFTER: usize = 1024 * 1024;

impl<'a> PartReader<'a> {
    pub(super) fn new(link: &'a Link<'a>) -> Self {
        Self {
            link,
            part: Vec::new(),
            at: 0,
            next: 0,
            whole: blake3::Hasher::new(),
            hash: None,
        }
    }

    /// Reads to the end, and checks that all of it is what the other device sent.
    pub(super) fn finish(mut self) -> io::Result<()> {
        let mut after = 0;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = self.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            after += read;
            if after > MOST_AFTER {
                return Err(self.link.fail("What came isn't a folder Misty can read."));
            }
        }
        let arrived = self.whole.finalize().to_hex();
        if self.hash.as_deref() != Some(arrived.as_str()) {
            return Err(self.link.fail("It was damaged on the way. Try again."));
        }
        Ok(())
    }
}

impl Read for PartReader<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.at == self.part.len() {
            if self.hash.is_some() || into.is_empty() {
                return Ok(0);
            }
            let part = self.link.get(self.next)?;
            self.next += 1;
            self.whole.update(&part.bytes);
            (self.part, self.at, self.hash) = (part.bytes, 0, part.hash);
        }
        let count = into.len().min(self.part.len() - self.at);
        into[..count].copy_from_slice(&self.part[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}
