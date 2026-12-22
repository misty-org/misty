pub mod browser_profiles;
pub mod keychain;
pub mod tabs;
pub mod environment;
pub mod misty_home;
pub mod misty_profiles;
pub mod store;

#[cfg(test)]
#[ctor::ctor]
fn isolate_tests() {
    ::files::paths::isolate_for_tests();
}
