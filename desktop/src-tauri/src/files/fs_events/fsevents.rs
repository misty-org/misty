// `stored_name` is adapted from Spacedrive's crates/fs-watcher/src/spelling.rs
// (https://github.com/spacedriveapp/spacedrive), Copyright 2026 Spacedrive Technology Inc.,
// licensed under the Apache License, Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0).
// Changed for Misty. See NOTICE.
use std::{
    ffi::{c_void, CString, OsString},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::NonNull,
    sync::atomic::Ordering,
};

use dispatch2::{DispatchQueue, DispatchRetained};
use misty_core::files::{disk::check_files_link, Access};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString};
use objc2_core_services::{
    kFSEventStreamCreateFlagFileEvents, kFSEventStreamCreateFlagNoDefer,
    kFSEventStreamCreateFlagUseCFTypes, kFSEventStreamCreateFlagUseExtendedData,
    kFSEventStreamCreateFlagWatchRoot, kFSEventStreamEventFlagEventIdsWrapped,
    kFSEventStreamEventFlagHistoryDone, kFSEventStreamEventFlagItemCreated,
    kFSEventStreamEventFlagItemRemoved, kFSEventStreamEventFlagItemRenamed,
    kFSEventStreamEventFlagKernelDropped, kFSEventStreamEventFlagMount,
    kFSEventStreamEventFlagMustScanSubDirs, kFSEventStreamEventFlagRootChanged,
    kFSEventStreamEventFlagUnmount, kFSEventStreamEventFlagUserDropped,
    kFSEventStreamEventIdSinceNow, ConstFSEventStreamRef, FSEventStreamContext,
    FSEventStreamCreate, FSEventStreamEventFlags, FSEventStreamEventId, FSEventStreamInvalidate,
    FSEventStreamRef, FSEventStreamRelease, FSEventStreamSetDispatchQueue,
    FSEventStreamSetExclusionPaths, FSEventStreamStart, FSEventStreamStop,
    FSEventsGetCurrentEventId,
};

use super::handler::{Change, Half, Raw};
use super::{feed, Root, LAST};

const LATENCY: f64 = 0.05;
const RESCAN: u32 = kFSEventStreamEventFlagMustScanSubDirs
    | kFSEventStreamEventFlagUserDropped
    | kFSEventStreamEventFlagKernelDropped
    | kFSEventStreamEventFlagEventIdsWrapped
    | kFSEventStreamEventFlagRootChanged
    | kFSEventStreamEventFlagMount
    | kFSEventStreamEventFlagUnmount;
const PATH_KEY: &str = "path";
const FILE_ID_KEY: &str = "fileID";

pub(super) fn current_id() -> u64 {
    // SAFETY: FSEventsGetCurrentEventId takes nothing and only reads the system's counter.
    unsafe { FSEventsGetCurrentEventId() }
}

pub(super) fn change(flag: u32) -> Change {
    if flag & RESCAN != 0 {
        Change::Overflow
    } else if flag & kFSEventStreamEventFlagItemRenamed != 0 {
        Change::Renamed(Half::Unknown)
    } else if flag & kFSEventStreamEventFlagItemRemoved != 0 {
        Change::Removed
    } else if flag & kFSEventStreamEventFlagItemCreated != 0 {
        Change::Created
    } else {
        Change::Modified
    }
}

fn entry_of(
    entry: &CFDictionary,
    path_key: &CFString,
    id_key: &CFString,
) -> Option<(PathBuf, Option<u64>)> {
    // SAFETY: with kFSEventStreamCreateFlagUseExtendedData each entry is a CFDictionary whose
    // "path" is a CFString and whose "fileID", when present, is a CFNumber; both stay valid for the
    // length of the callback.
    let (path, inode) = unsafe {
        let path = entry
            .value((path_key as *const CFString).cast())
            .cast::<CFString>()
            .as_ref()?;
        let inode = entry
            .value((id_key as *const CFString).cast())
            .cast::<CFNumber>()
            .as_ref()
            .and_then(CFNumber::as_i64)
            .and_then(|inode| u64::try_from(inode).ok());
        (PathBuf::from(path.to_string()), inode)
    };
    Some((path, inode))
}

unsafe extern "C-unwind" fn on_events(
    _stream: ConstFSEventStreamRef,
    _info: *mut c_void,
    count: usize,
    paths: NonNull<c_void>,
    flags: NonNull<FSEventStreamEventFlags>,
    ids: NonNull<FSEventStreamEventId>,
) {
    // SAFETY: with kFSEventStreamCreateFlagUseCFTypes FSEvents hands a CFArray of `count` entries,
    // valid for the length of this call.
    let entries: &CFArray = unsafe { paths.cast::<CFArray>().as_ref() };
    let path_key = CFString::from_static_str(PATH_KEY);
    let id_key = CFString::from_static_str(FILE_ID_KEY);
    let mut raws = Vec::with_capacity(count);
    for index in 0..count.min(entries.count().max(0) as usize) {
        // SAFETY: FSEvents hands `count` flags and ids beside the array, and `index` is below the
        // array's count, whose entries are CFDictionaries.
        let (flag, id, entry) = unsafe {
            (
                *flags.as_ptr().add(index),
                *ids.as_ptr().add(index),
                entries
                    .value_at_index(index as isize)
                    .cast::<CFDictionary>()
                    .as_ref(),
            )
        };
        if flag & kFSEventStreamEventFlagHistoryDone != 0 {
            continue;
        }
        LAST.fetch_max(id, Ordering::SeqCst);
        let Some((path, inode)) = entry.and_then(|entry| entry_of(entry, &path_key, &id_key))
        else {
            continue;
        };
        raws.push(Raw {
            inode,
            ..Raw::new(path, change(flag), id)
        });
    }
    feed(raws);
}

pub(super) fn spelled(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return true;
    };
    if check_files_link(path, Access::Read).is_err() {
        return true;
    }
    let Ok(stored) = stored_name(path) else {
        return true;
    };
    stored.as_os_str() == name
        || stored.to_string_lossy().to_lowercase() != name.to_string_lossy().to_lowercase()
}

fn stored_name(path: &Path) -> std::io::Result<OsString> {
    let c_path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: attrlist is plain data, and all zeroes is a valid empty request.
    let mut request: libc::attrlist = unsafe { std::mem::zeroed() };
    request.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    request.commonattr = libc::ATTR_CMN_NAME;
    let mut buffer = [0u8; 4 + 8 + 1024];
    // SAFETY: c_path is a NUL-terminated path, request a filled attrlist, and buffer is writable
    // for its whole length, which is what getattrlist is told.
    let result = unsafe {
        libc::getattrlist(
            c_path.as_ptr(),
            (&mut request as *mut libc::attrlist).cast(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            libc::FSOPT_NOFOLLOW,
        )
    };
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let field = |at: usize| [buffer[at], buffer[at + 1], buffer[at + 2], buffer[at + 3]];
    let offset = i32::from_ne_bytes(field(4));
    let length = u32::from_ne_bytes(field(8)) as usize;
    let start = usize::try_from(4 + i64::from(offset))
        .map_err(|_| std::io::Error::other("getattrlist name offset out of range"))?;
    let name = buffer
        .get(start..start + length)
        .ok_or_else(|| std::io::Error::other("getattrlist name out of range"))?;
    let name = name.strip_suffix(&[0]).unwrap_or(name);
    Ok(OsString::from_vec(name.to_vec()))
}

pub(super) struct Stream {
    raw: FSEventStreamRef,
    _queue: DispatchRetained<DispatchQueue>,
}

// SAFETY: an FSEvents stream may be stopped and released from any thread, and this one is only
// touched by its owner under the hub's lock.
unsafe impl Send for Stream {}

impl Stream {
    pub(super) fn start(
        roots: &[Root],
        quiet: &[PathBuf],
        since: Option<u64>,
    ) -> Result<Self, String> {
        let names: Vec<CFRetained<CFString>> = roots
            .iter()
            .map(|root| CFString::from_str(&root.path.to_string_lossy()))
            .collect();
        let array = CFArray::from_retained_objects(&names);
        let mut context = FSEventStreamContext {
            version: 0,
            info: std::ptr::null_mut(),
            retain: None,
            release: None,
            copyDescription: None,
        };
        let flags = kFSEventStreamCreateFlagFileEvents
            | kFSEventStreamCreateFlagNoDefer
            | kFSEventStreamCreateFlagWatchRoot
            | kFSEventStreamCreateFlagUseCFTypes
            | kFSEventStreamCreateFlagUseExtendedData;
        // SAFETY: the callback matches FSEventStreamCallback, the context outlives the call
        // (FSEvents copies it), and the array holds CFStrings as FSEvents expects.
        let raw = unsafe {
            FSEventStreamCreate(
                None,
                Some(on_events),
                &mut context,
                array.as_opaque(),
                since.unwrap_or(kFSEventStreamEventIdSinceNow),
                LATENCY,
                flags,
            )
        };
        if raw.is_null() {
            return Err("Files couldn't follow changes on the disk.".into());
        }
        if !quiet.is_empty() {
            let excluded: Vec<CFRetained<CFString>> = quiet
                .iter()
                .map(|path| CFString::from_str(&path.to_string_lossy()))
                .collect();
            let excluded = CFArray::from_retained_objects(&excluded);
            // SAFETY: raw is a stream just created and not yet started, and the array holds
            // CFStrings of absolute paths, as FSEventStreamSetExclusionPaths expects.
            unsafe { FSEventStreamSetExclusionPaths(raw, excluded.as_opaque()) };
        }
        let queue = DispatchQueue::new("com.misty.files.events", None);
        // SAFETY: raw is a stream just created and not yet started; the queue lives as long as the
        // stream, which is stopped and released in Drop before the queue goes.
        let started = unsafe {
            FSEventStreamSetDispatchQueue(raw, Some(&*queue));
            FSEventStreamStart(raw)
        };
        if !started {
            // SAFETY: raw is valid, never started, and released exactly once here.
            unsafe {
                FSEventStreamInvalidate(raw);
                FSEventStreamRelease(raw);
            }
            return Err("Files couldn't follow changes on the disk.".into());
        }
        Ok(Self { raw, _queue: queue })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: raw was started in `start` and is stopped, invalidated and released once.
        unsafe {
            FSEventStreamStop(self.raw);
            FSEventStreamInvalidate(self.raw);
            FSEventStreamRelease(self.raw);
        }
    }
}
