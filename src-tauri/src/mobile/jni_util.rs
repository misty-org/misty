#![allow(dead_code)]

use jni::{
    errors::Result as JniResult,
    objects::{JClass, JObject, JString},
    sys::{jint, JNI_VERSION_1_6},
    JNIEnv, JavaVM,
};
use std::{ffi::c_void, path::PathBuf, sync::OnceLock};

const UNAVAILABLE: &str = "Android is unavailable";

static VM: OnceLock<JavaVM> = OnceLock::new();

#[allow(non_snake_case)]
#[no_mangle]
pub extern "system" fn JNI_OnLoad(vm: JavaVM, _reserved: *mut c_void) -> jint {
    let _ = VM.set(vm);
    JNI_VERSION_1_6
}

pub fn vm() -> Result<&'static JavaVM, String> {
    VM.get().ok_or_else(|| UNAVAILABLE.to_owned())
}

pub fn with_env<T>(work: impl FnOnce(&mut JNIEnv) -> Result<T, String>) -> Result<T, String> {
    let mut env = vm()?
        .attach_current_thread()
        .map_err(|_| UNAVAILABLE.to_owned())?;
    work(&mut env)
}

pub fn cleared<T>(env: &mut JNIEnv, result: JniResult<T>, message: &str) -> Result<T, String> {
    result.map_err(|_| {
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        message.to_owned()
    })
}

pub fn load_class<'local>(
    env: &mut JNIEnv<'local>,
    activity: &JObject,
    name: &str,
) -> Result<JClass<'local>, String> {
    let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[]);
    let loader = cleared(env, loader.and_then(|value| value.l()), UNAVAILABLE)?;
    let name = env.new_string(name);
    let name = cleared(env, name, UNAVAILABLE)?;
    let class = env.call_method(
        &loader,
        "loadClass",
        "(Ljava/lang/String;)Ljava/lang/Class;",
        &[(&name).into()],
    );
    let class = cleared(env, class.and_then(|value| value.l()), UNAVAILABLE)?;
    Ok(JClass::from(class))
}

pub fn files_dir(env: &mut JNIEnv, context: &JObject) -> Result<PathBuf, String> {
    context_dir(env, context, "getFilesDir")
}

pub fn no_backup_files_dir(env: &mut JNIEnv, context: &JObject) -> Result<PathBuf, String> {
    context_dir(env, context, "getNoBackupFilesDir")
}

fn context_dir(env: &mut JNIEnv, context: &JObject, getter: &str) -> Result<PathBuf, String> {
    let dir = env.call_method(context, getter, "()Ljava/io/File;", &[]);
    let dir = cleared(env, dir.and_then(|value| value.l()), UNAVAILABLE)?;
    let path = env.call_method(&dir, "getAbsolutePath", "()Ljava/lang/String;", &[]);
    let path = JString::from(cleared(env, path.and_then(|value| value.l()), UNAVAILABLE)?);
    let path: JniResult<String> = env.get_string(&path).map(Into::into);
    let path = cleared(env, path, UNAVAILABLE)?;
    Ok(PathBuf::from(path))
}
