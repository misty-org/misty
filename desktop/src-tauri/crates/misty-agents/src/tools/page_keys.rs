//! The keys and devices `browser.*` commands know by name, which the page layer in the desktop app reads too.

/// The keys an agent can press. Letters aren't among them: outside a field they are shortcuts, and no one could say
/// what one does.
pub const NAMES: &[&str] = &[
    "Enter",
    "Escape",
    "Tab",
    "Space",
    "Backspace",
    "Delete",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
    "PageUp",
    "PageDown",
];

pub const DEVICES: &[&str] = &[
    "iphone",
    "iphone-max",
    "iphone-se",
    "ipad",
    "pixel",
    "galaxy",
    "laptop",
    "desktop",
];
