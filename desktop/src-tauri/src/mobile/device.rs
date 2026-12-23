use std::sync::{Mutex, OnceLock};

use super::secrets;

const ACCOUNT: &str = "device";
const MAX_NAME: usize = 64;

static ID: Mutex<Option<String>> = Mutex::new(None);
static NAME: OnceLock<String> = OnceLock::new();

fn is_device_id(text: &str) -> bool {
    text.strip_prefix("dev_")
        .and_then(|rest| uuid::Uuid::parse_str(rest).ok().map(|id| (rest, id)))
        .is_some_and(|(rest, id)| id.hyphenated().to_string() == rest)
}

fn fresh() -> String {
    format!("dev_{}", uuid::Uuid::new_v4().hyphenated())
}

fn kept_or_new(
    read: impl FnOnce() -> Result<Option<String>, String>,
    write: impl FnOnce(&str) -> Result<(), String>,
) -> Option<String> {
    match read() {
        Ok(Some(id)) if is_device_id(&id) => Some(id),
        Ok(_) => {
            let id = fresh();
            write(&id).ok().map(|()| id)
        }
        Err(_) => None,
    }
}

pub fn id() -> Option<String> {
    let mut held = ID.lock().ok()?;
    if held.is_none() {
        *held = kept_or_new(|| secrets::read(ACCOUNT), |id| secrets::write(ACCOUNT, id));
    }
    held.clone()
}

pub fn rotate_id() -> Option<String> {
    let mut held = ID.lock().ok()?;
    let id = fresh();
    secrets::write(ACCOUNT, &id).ok()?;
    *held = Some(id.clone());
    Some(id)
}

pub fn name() -> String {
    NAME.get()
        .cloned()
        .unwrap_or_else(|| fallback_name().to_owned())
}

fn fallback_name() -> &'static str {
    if cfg!(target_os = "android") {
        "Android"
    } else {
        "iPhone"
    }
}

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn clean(name: &str) -> Option<String> {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let clean = clean.trim();
    (!clean.is_empty()).then(|| clean.to_owned())
}

#[cfg(target_os = "ios")]
pub fn learn_name() {
    let Some(marker) = objc2::MainThreadMarker::new() else {
        return;
    };
    let model = objc2_ui_kit::UIDevice::currentDevice(marker)
        .model()
        .to_string();
    if let Some(name) = clean(&model) {
        let _ = NAME.set(name);
    }
}

#[cfg(target_os = "android")]
pub fn learn_name() {
    use jni::objects::JString;
    let found = super::jni_util::with_env(|env| {
        let model = crate::mobile::jni_util::cleared_after!(
            env,
            env.get_static_field("android/os/Build", "MODEL", "Ljava/lang/String;")
                .and_then(|v| v.l()),
            "Model unavailable",
        )?;
        let jstr = JString::from(model);
        let text: jni::errors::Result<String> = env.get_string(&jstr).map(Into::into);
        crate::mobile::jni_util::cleared_after!(env, text, "Model unavailable")
    });
    if let Ok(model) = found {
        if let Some(name) = clean(&model) {
            let _ = NAME.set(name);
        }
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub fn learn_name() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_id_is_the_servers_shape() {
        let id = fresh();
        assert!(is_device_id(&id));
        assert!(!is_device_id(&id.to_uppercase()));
        assert!(!is_device_id("dev_"));
        assert!(!is_device_id(&id.replace('-', "")));
        assert!(!is_device_id(&id[4..]));
    }

    #[test]
    fn a_kept_id_is_used_and_a_missing_one_is_made_and_kept() {
        let kept = fresh();
        assert_eq!(
            kept_or_new(
                || Ok(Some(kept.clone())),
                |_| panic!("kept ids are not rewritten")
            ),
            Some(kept)
        );
        let mut written = None;
        let made = kept_or_new(
            || Ok(None),
            |id| {
                written = Some(id.to_owned());
                Ok(())
            },
        );
        assert_eq!(made, written);
        assert!(made.is_some_and(|id| is_device_id(&id)));
        let replaced = kept_or_new(|| Ok(Some("dev_nonsense".into())), |_| Ok(()));
        assert!(replaced.is_some_and(|id| is_device_id(&id)));
    }

    #[test]
    fn an_unreadable_keychain_never_replaces_the_id() {
        assert_eq!(
            kept_or_new(|| Err("locked".into()), |_| panic!("nothing is written")),
            None
        );
        assert_eq!(kept_or_new(|| Ok(None), |_| Err("locked".into())), None);
    }

    #[test]
    fn a_name_is_cleaned() {
        assert_eq!(clean(" iPad\n").as_deref(), Some("iPad"));
        assert_eq!(clean("  "), None);
        assert_eq!(
            clean(&"x".repeat(100)).map(|name| name.len()),
            Some(MAX_NAME)
        );
    }
}
