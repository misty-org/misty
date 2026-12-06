use tauri::{Manager, Runtime, WebviewWindowBuilder};

const STORE_FILE: &str = "app-store";

fn store_identifier(home: &std::path::Path) -> Option<[u8; 16]> {
    let path = home.join(STORE_FILE);
    if let Ok(text) = file_access::fs::read_to_string(&path) {
        if let Ok(id) = uuid::Uuid::parse_str(text.trim()) {
            return Some(*id.as_bytes());
        }
    }
    let id = uuid::Uuid::new_v4();
    file_access::fs::create_dir_all(home).ok()?;
    file_access::fs::write(&path, id.hyphenated().to_string()).ok()?;
    Some(*id.as_bytes())
}

pub(crate) trait OwnStore {
    fn own_store(self) -> Self;
}

impl<R: Runtime, M: Manager<R>> OwnStore for WebviewWindowBuilder<'_, R, M> {
    fn own_store(self) -> Self {
        own_store(self)
    }
}

fn own_store<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    let Some(home) = file_access::paths::misty_home_dir() else {
        return builder;
    };
    #[cfg(target_os = "macos")]
    {
        match store_identifier(&home) {
            Some(id) => builder.data_store_identifier(id),
            None => builder,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = store_identifier;
        let folder = home.join("app-webview");
        let _ = file_access::fs::create_dir_all(&folder);
        builder.data_directory(folder)
    }
}
