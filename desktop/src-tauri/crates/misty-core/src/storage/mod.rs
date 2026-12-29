pub mod browser_profiles;
pub mod environment;
pub mod keychain;
pub mod misty_home;
pub mod misty_profiles;
pub mod store;
pub mod tabs;

#[cfg(test)]
#[ctor::ctor]
fn isolate_tests() {
    crate::files::paths::isolate_for_tests();
}
