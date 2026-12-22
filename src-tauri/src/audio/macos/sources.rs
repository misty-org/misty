use super::{global, SYSTEM};



use objc2_core_audio::{
    kAudioHardwarePropertyProcessObjectList
,
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertySelector,
};


use std::mem::size_of;
use std::ptr::{self, NonNull};

pub(super) fn number(object: AudioObjectID, selector: AudioObjectPropertySelector) -> Option<u32> {
    let address = global(selector);
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: every pointer is to a live local of the size passed.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

pub(super) fn process_objects() -> Vec<AudioObjectID> {
    let address = global(kAudioHardwarePropertyProcessObjectList);
    let mut size: u32 = 0;
    // SAFETY: every pointer is to a live local.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            SYSTEM,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let mut objects: Vec<AudioObjectID> = vec![0; size as usize / size_of::<AudioObjectID>()];
    if objects.is_empty() {
        return objects;
    }
    // SAFETY: `objects` holds `size` bytes, and Core Audio writes no more than that.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(objects.as_mut_slice()).cast(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    objects.truncate(size as usize / size_of::<AudioObjectID>());
    objects
}

