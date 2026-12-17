// Zoom presets from T3 packages/contracts/src/preview.ts (T3 Tools Inc., see NOTICE).
// Desktop page presentation. Only a person window can ask to alter the
// appearance of one of its own tabs, never a page currently driven by a task.
use crate::browser::*;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Appearance {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Presentation {
    zoom: u16,
    appearance: Appearance,
    viewport: Option<[u16; 2]>,
}

impl Presentation {
    fn valid(self) -> bool {
        // T3's PREVIEW_ZOOM_LEVELS, expressed as percentages, and the same
        // viewport bounds as the native page runtime.
        matches!(
            self.zoom,
            25 | 33
                | 50
                | 67
                | 75
                | 80
                | 90
                | 100
                | 110
                | 125
                | 150
                | 175
                | 200
                | 250
                | 300
                | 400
                | 500
        ) && self
            .viewport
            .is_none_or(|size| size.iter().all(|n| (200..=4000).contains(n)))
    }
    fn frame(
        self,
        position: LogicalPosition<f64>,
        size: LogicalSize<f64>,
    ) -> (LogicalPosition<f64>, LogicalSize<f64>, f64) {
        let factor = f64::from(self.zoom) / 100.;
        let Some([width, height]) = self.viewport else {
            return (position, size, factor);
        };
        let target = (f64::from(width), f64::from(height));
        let fit =
            misty_page_runtime::fit([position.x, position.y, size.width, size.height], target);
        let (width, height, scale) = misty_page_runtime::snap(&fit, target);
        (
            LogicalPosition::new(fit.x.round(), fit.y.round()),
            LogicalSize::new(width, height),
            (scale * factor).clamp(0.01, 5.),
        )
    }
}

fn eligible(id: &str, session: Option<&BrowserSession>) -> bool {
    // An incognito preview can only be created by create::preview after
    // checking the terminal, its owner, its grant and its exact origin.
    if let Some(key) = id.strip_prefix("preview-") {
        return session.is_none() && uuid::Uuid::parse_str(key).is_ok();
    }
    is_agent_page(id)
        && session.is_some_and(|s| {
            s.scope_id.starts_with("person-")
                && s.agent_run_id.as_deref().is_none_or(str::is_empty)
                && !agent_controls_page(s)
        })
}

pub(super) fn permitted(
    app: &AppHandle,
    view: &Webview,
    caller: &Webview,
    id: &str,
    requested: Presentation,
) -> Result<Option<Presentation>, String> {
    if !app_windows::is_person_window(caller.label())
        || caller.window().label() != view.window().label()
    {
        return Err("browser_window_mismatch".into());
    }
    if !requested.valid() {
        return Err("browser_invalid_display".into());
    }
    let state = app.state::<BrowserSessionState>();
    let sessions = state
        .sessions
        .lock()
        .map_err(|_| "browser_state_unavailable")?;
    // A new task may just have claimed this page. Its normal layout and
    // emulation still take precedence over a stale renderer preference.
    Ok((cfg!(any(target_os = "macos", windows))
        && eligible(id, sessions.get(id))
        && !super::emulated_size::has_emulation(view.label()))
    .then_some(requested))
}

pub(super) fn layout(
    settings: Option<Presentation>,
    position: LogicalPosition<f64>,
    size: LogicalSize<f64>,
) -> (LogicalPosition<f64>, LogicalSize<f64>, Option<f64>) {
    let Some(settings) = settings else {
        return (position, size, None);
    };
    let (position, size, zoom) = settings.frame(position, size);
    (position, size, Some(zoom))
}

pub(super) async fn apply(view: &Webview, settings: Presentation, zoom: f64) -> Result<(), String> {
    let previous =
        super::emulated_size::display_for(view.label()).unwrap_or((1.0, Appearance::System));
    if zoom != previous.0 {
        super::native_page::set_zoom(view, zoom)?;
    }
    if settings.appearance != previous.1 {
        let scheme = match settings.appearance {
            Appearance::System => "no-preference",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        };
        // Leave media, user agent, origin, page permissions and storage alone.
        super::native_page::emulate(view, json!({ "colorScheme": scheme })).await?;
    }
    super::emulated_size::remember_display(view.label(), zoom, settings.appearance);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_automation_scopes_locks_and_unverified_previews() {
        let mut page = BrowserSession {
            scope_id: "person-1".into(),
            ..Default::default()
        };
        assert!(eligible("agent-a", Some(&page)));
        assert!(!eligible("agent-a", None));
        page.agent_input_locked = true;
        assert!(!eligible("agent-a", Some(&page)));
        page.agent_input_locked = false;
        page.agent_run_id = Some("running-task".into());
        assert!(!eligible("agent-a", Some(&page)));
        page.agent_run_id = None;
        page.scope_id = "other-task".into();
        assert!(!eligible("agent-a", Some(&page)));
        assert!(!eligible("preview-invalid", None));
        let preview = format!("preview-{}", uuid::Uuid::new_v4());
        assert!(eligible(&preview, None));
        assert!(!eligible(&preview, Some(&page)));
    }

    #[test]
    fn accepts_only_supported_page_settings() {
        let mut p = Presentation {
            zoom: 125,
            appearance: Appearance::System,
            viewport: None,
        };
        assert!(p.valid());
        p.viewport = Some([390, 844]);
        assert!(p.valid());
        p.viewport = Some([0, 844]);
        assert!(!p.valid());
        p.viewport = None;
        p.zoom = 501;
        assert!(!p.valid());
        for bad in [
            json!({"zoom":100,"appearance":"light","url":"other"}),
            json!({"zoom":100,"appearance":"auto"}),
            json!({"zoom":-4,"appearance":"light"}),
        ] {
            assert!(serde_json::from_value::<Presentation>(bad).is_err());
        }
    }

    #[test]
    fn fits_and_centers_the_selected_viewport_with_independent_page_zoom() {
        let position = LogicalPosition::new(10., 15.);
        let size = LogicalSize::new(720., 450.);
        let mut p = Presentation {
            zoom: 125,
            appearance: Appearance::Dark,
            viewport: None,
        };
        assert_eq!(p.frame(position, size), (position, size, 1.25));
        p.viewport = Some([1440, 900]);
        let (at, frame, scale) = p.frame(position, size);
        assert_eq!(at, position);
        assert_eq!(frame, size);
        assert!((0.62..=0.625).contains(&scale));
        p.viewport = Some([320, 400]);
        assert_eq!(
            p.frame(position, size),
            (
                LogicalPosition::new(210., 40.),
                LogicalSize::new(320., 400.),
                1.25
            )
        );
    }
}
