//! Dialog and context-menu CEF handler wrappers split out of `handlers.rs`.

use crate::{BrowserEngineEvent, CefBrowserManager};
use cef::*;
use std::sync::Arc;

wrap_jsdialog_handler! {
    // An agent's page never opens a system dialog. It waits for the agent's answer instead.
    pub struct AgentDialogHandler {
        tab_id: String,
    }

    impl JsdialogHandler {
        fn on_jsdialog(
            &self,
            _browser: Option<&mut Browser>,
            _origin_url: Option<&CefString>,
            dialog_type: JsdialogType,
            message_text: Option<&CefString>,
            default_prompt_text: Option<&CefString>,
            callback: Option<&mut JsdialogCallback>,
            _suppress_message: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let kind = if dialog_type == JsdialogType::CONFIRM {
                "confirm"
            } else if dialog_type == JsdialogType::PROMPT {
                "prompt"
            } else {
                "alert"
            };
            let text = |value: Option<&CefString>| value.map(|v| v.to_string()).unwrap_or_default();
            let Some(callback) = callback else {
                return 0;
            };
            crate::live::hold_dialog(
                &self.tab_id,
                kind,
                text(message_text),
                (kind == "prompt").then(|| text(default_prompt_text)),
                callback.clone(),
            );
            1
        }

        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            message_text: Option<&CefString>,
            _is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                return 0;
            };
            let message = message_text.map(|v| v.to_string()).unwrap_or_default();
            crate::live::hold_dialog(&self.tab_id, "beforeunload", message, None, callback.clone());
            1
        }

        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            crate::live::drop_dialog(&self.tab_id);
        }
    }
}

fn is_chrome(tab_id: &str) -> bool {
    crate::chrome::owns(tab_id)
}

wrap_jsdialog_handler! {
    // A person's page shows its own dialogs, except that one Misty is closing doesn't argue.
    pub struct ClosingDialogHandler {
        tab_id: String,
    }

    impl JsdialogHandler {
        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            _is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            if let Some(callback) = callback.filter(|_| crate::chrome::closing(&self.tab_id)) {
                callback.cont(1, None);
                return 1;
            }
            0
        }
    }
}

const MENU_ID_INSPECT: i32 = 26501;
const MENU_ID_OPEN_LINK: i32 = 26502;
const MENU_ID_COPY_LINK: i32 = 26503;
const MENU_ID_SAVE_LINK: i32 = 26504;
const MENU_ID_OPEN_IMAGE: i32 = 26505;
const MENU_ID_COPY_IMAGE: i32 = 26506;
const MENU_ID_SAVE_IMAGE: i32 = 26507;
const MENU_ID_SEARCH: i32 = 26508;

/// The links and text under a right-click.
struct Pointed {
    link: String,
    image: String,
    selection: String,
}

impl Pointed {
    fn at(params: Option<&mut ContextMenuParams>) -> Self {
        let Some(params) = params else {
            return Self {
                link: String::new(),
                image: String::new(),
                selection: String::new(),
            };
        };
        let web = |url: String| {
            (url.starts_with("https://") || url.starts_with("http://"))
                .then_some(url)
                .unwrap_or_default()
        };
        let source = CefString::from(&params.source_url()).to_string();
        Self {
            link: web(CefString::from(&params.link_url()).to_string()),
            image: if params.has_image_contents() != 0 {
                web(source)
            } else {
                String::new()
            },
            selection: CefString::from(&params.selection_text())
                .to_string()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

fn add_inspect(model: &MenuModel) {
    model.add_item(MENU_ID_INSPECT, Some(&CefString::from("Inspect")));
}

wrap_context_menu_handler! {
    pub struct MistyContextMenuHandler {
        tab_id: String,
        is_agent_tab: bool,
        manager: Arc<CefBrowserManager>,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            let Some(model) = model else {
                return;
            };
            if self.is_agent_tab && !crate::handlers::owner_has(&self.manager, &self.tab_id) {
                // An agent's right click is for the website's own menu. A system menu would stop the page.
                model.clear();
                return;
            }
            if self.is_agent_tab || is_chrome(&self.tab_id) {
                return;
            }
            if model.count() > 0 {
                model.add_separator();
            }
            let add = |rows: &[(i32, &str)]| {
                for (id, label) in rows {
                    model.add_item(*id, Some(&CefString::from(*label)));
                }
                model.add_separator();
            };
            let pointed = Pointed::at(params);
            if !pointed.link.is_empty() {
                add(&[
                    (MENU_ID_OPEN_LINK, "Open Link in New Tab"),
                    (MENU_ID_COPY_LINK, "Copy Link"),
                    (MENU_ID_SAVE_LINK, "Download Linked File"),
                ]);
            }
            if !pointed.image.is_empty() {
                add(&[
                    (MENU_ID_OPEN_IMAGE, "Open Image in New Tab"),
                    (MENU_ID_COPY_IMAGE, "Copy Image Address"),
                    (MENU_ID_SAVE_IMAGE, "Save Image"),
                ]);
            }
            if !pointed.selection.is_empty() {
                let mut words: String = pointed.selection.chars().take(30).collect();
                if words.len() < pointed.selection.len() {
                    words.push('…');
                }
                add(&[(MENU_ID_SEARCH, &format!("Search for “{words}”"))]);
            }
            add_inspect(model);
        }

        fn on_context_menu_command(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: ::std::os::raw::c_int,
            _event_flags: EventFlags,
        ) -> ::std::os::raw::c_int {
            if self.is_agent_tab {
                return 0;
            }
            if is_chrome(&self.tab_id) {
                use crate::chrome::MenuRow;
                let Some(row) = crate::chrome::menu_row(command_id) else {
                    return 0;
                };
                let pointed = Pointed::at(params);
                let open = |disposition: &str| BrowserEngineEvent::PopupRequested {
                    source_tab_id: self.tab_id.clone(),
                    target_url: pointed.link.clone(),
                    disposition: disposition.to_owned(),
                };
                self.manager.emit(match row {
                    MenuRow::OpenLink => open("NEW_BACKGROUND_TAB"),
                    MenuRow::OpenLinkPrivately => open("OFF_THE_RECORD"),
                    MenuRow::Search => BrowserEngineEvent::SearchRequested {
                        tab_id: self.tab_id.clone(),
                        text: pointed.selection.chars().take(1000).collect(),
                    },
                });
                return 1;
            }
            let Some(host) = browser.and_then(|b| b.host()) else {
                return 0;
            };
            if (MENU_ID_OPEN_LINK..=MENU_ID_SEARCH).contains(&command_id) {
                let pointed = Pointed::at(params);
                let open = |url: String| BrowserEngineEvent::PopupRequested {
                    source_tab_id: self.tab_id.clone(),
                    target_url: url,
                    disposition: "NEW_BACKGROUND_TAB".to_owned(),
                };
                let save = |url: &str| host.start_download(Some(&CefString::from(url)));
                match command_id {
                    MENU_ID_OPEN_LINK => self.manager.emit(open(pointed.link)),
                    MENU_ID_OPEN_IMAGE => self.manager.emit(open(pointed.image)),
                    MENU_ID_COPY_LINK => self
                        .manager
                        .emit(BrowserEngineEvent::CopyRequested { text: pointed.link }),
                    MENU_ID_COPY_IMAGE => self
                        .manager
                        .emit(BrowserEngineEvent::CopyRequested { text: pointed.image }),
                    MENU_ID_SAVE_LINK => save(&pointed.link),
                    MENU_ID_SAVE_IMAGE => save(&pointed.image),
                    _ => self.manager.emit(BrowserEngineEvent::SearchRequested {
                        tab_id: self.tab_id.clone(),
                        text: pointed.selection.chars().take(1000).collect(),
                    }),
                }
                return 1;
            }
            if command_id != MENU_ID_INSPECT {
                return 0;
            }
            let point = params.map(|p| Point {
                x: p.xcoord(),
                y: p.ycoord(),
            });
            let window = WindowInfo {
                runtime_style: RuntimeStyle::ALLOY,
                ..Default::default()
            };
            host.show_dev_tools(
                Some(&window),
                None,
                Some(&BrowserSettings::default()),
                point.as_ref(),
            );
            1
        }
    }
}
