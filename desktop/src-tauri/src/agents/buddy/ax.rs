//! Accessibility-tree state for Buddy (macOS): a text snapshot of the
//! frontmost app's controls — role, label, frame, supported actions — with
//! stable refs the model can press or fill directly. For a large class of
//! tasks this replaces the screenshot round-trip entirely: the tree is a few
//! KB of text instead of a vision token payload, and the model reads it far
//! faster.
//!
//! Pure FFI over ApplicationServices (AX) and CoreFoundation; no extra
//! crates. Everything is a no-op error on other platforms — the MCP tools
//! stay registered everywhere and report the platform limit honestly.

#[cfg(target_os = "macos")]
use std::ffi::{c_void, CString};
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(target_os = "macos")]
use std::sync::Mutex;

#[cfg(target_os = "macos")]
#[allow(non_snake_case, non_camel_case_types)]
mod ffi {
    use super::*;

    pub type CFTypeRef = *const c_void;
    pub type CFStringRef = *const c_void;
    pub type CFArrayRef = *const c_void;
    pub type AXUIElementRef = *mut c_void;
    pub type AXValueRef = *const c_void;
    pub type AXError = i32;
    pub const AX_SUCCESS: AXError = 0;
    pub const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    pub const AX_VALUE_TYPE_CGPOINT: u32 = 1;
    pub const AX_VALUE_TYPE_CGSIZE: u32 = 2;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGPoint {
        pub x: f64,
        pub y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGSize {
        pub width: f64,
        pub height: f64,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        pub fn CFStringCreateWithCString(
            alloc: *const c_void,
            cstr: *const std::ffi::c_char,
            encoding: u32,
        ) -> CFStringRef;
        pub fn CFStringGetCStringPtr(string: CFStringRef, encoding: u32)
            -> *const std::ffi::c_char;
        pub fn CFStringGetCString(
            string: CFStringRef,
            buffer: *mut std::ffi::c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> bool;
        pub fn CFArrayGetCount(array: CFArrayRef) -> isize;
        pub fn CFArrayGetValueAtIndex(array: CFArrayRef, index: isize) -> *const c_void;
        pub fn CFBooleanGetValue(boolean: CFTypeRef) -> bool;
        pub fn CFRetain(value: CFTypeRef) -> CFTypeRef;
        pub fn CFRelease(value: CFTypeRef);
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        pub fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        pub fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> AXError;
        pub fn AXUIElementSetAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: CFTypeRef,
        ) -> AXError;
        pub fn AXUIElementPerformAction(element: AXUIElementRef, action: CFStringRef) -> AXError;
        pub fn AXUIElementGetPid(element: AXUIElementRef, pid: *mut i32) -> AXError;
        pub fn AXUIElementCopyElementAtPosition(
            application: AXUIElementRef,
            x: f32,
            y: f32,
            element: *mut AXUIElementRef,
        ) -> AXError;
        pub fn AXValueGetValue(value: AXValueRef, value_type: u32, out: *mut c_void) -> bool;
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::ffi::*;
    use super::*;

    struct RawElement(AXUIElementRef);
    unsafe impl Send for RawElement {}
    unsafe impl Sync for RawElement {}
    impl Drop for RawElement {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0 as CFTypeRef) }
        }
    }

    pub struct AxNode {
        element: RawElement,
        actions: &'static [&'static str],
    }

    pub struct AxState {
        pub id: String,
        nodes: Vec<AxNode>,
    }

    static CURRENT: Mutex<Option<AxState>> = Mutex::new(None);
    static STATE_SEQ: AtomicU64 = AtomicU64::new(0);

    fn cfstring(text: &str) -> CFStringRef {
        let cstr = CString::new(text).unwrap_or_else(|_| CString::new("").unwrap());
        unsafe {
            CFStringCreateWithCString(std::ptr::null(), cstr.as_ptr(), K_CF_STRING_ENCODING_UTF8)
        }
    }

    fn release(value: CFTypeRef) {
        if !value.is_null() {
            unsafe { CFRelease(value) }
        }
    }

    fn copy_attr_result(element: AXUIElementRef, name: &str) -> Result<CFTypeRef, AXError> {
        let attr = cfstring(name);
        let mut value: CFTypeRef = std::ptr::null();
        let status = unsafe { AXUIElementCopyAttributeValue(element, attr, &mut value) };
        release(attr as CFTypeRef);
        if status != AX_SUCCESS {
            if std::env::var_os("MISTY_AX_DEBUG").is_some() {
                eprintln!("[ax] copy_attr {name} failed: AXError {status}");
            }
            return Err(status);
        }
        Ok(value)
    }

    const AX_ERROR_API_DISABLED: AXError = -25204;

    fn copy_attr(element: AXUIElementRef, name: &str) -> CFTypeRef {
        copy_attr_result(element, name).unwrap_or(std::ptr::null())
    }

    fn string_attr(element: AXUIElementRef, name: &str) -> Option<String> {
        let value = copy_attr(element, name);
        if value.is_null() {
            return None;
        }
        let text = unsafe {
            let ptr = CFStringGetCStringPtr(value as CFStringRef, K_CF_STRING_ENCODING_UTF8);
            if !ptr.is_null() {
                Some(std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned())
            } else {
                let mut buffer = vec![0i8; 1024];
                if CFStringGetCString(
                    value as CFStringRef,
                    buffer.as_mut_ptr(),
                    buffer.len() as isize,
                    K_CF_STRING_ENCODING_UTF8,
                ) {
                    Some(
                        std::ffi::CStr::from_ptr(buffer.as_ptr())
                            .to_string_lossy()
                            .into_owned(),
                    )
                } else {
                    None
                }
            }
        };
        release(value);
        let text = text?.trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    fn bool_attr(element: AXUIElementRef, name: &str) -> bool {
        let value = copy_attr(element, name);
        if value.is_null() {
            return false;
        }
        let result = unsafe { CFBooleanGetValue(value) };
        release(value);
        result
    }

    fn point_attr(element: AXUIElementRef, name: &str) -> Option<(f64, f64)> {
        let value = copy_attr(element, name);
        if value.is_null() {
            return None;
        }
        let mut point = CGPoint::default();
        let ok = unsafe {
            AXValueGetValue(
                value as AXValueRef,
                AX_VALUE_TYPE_CGPOINT,
                &mut point as *mut CGPoint as *mut c_void,
            )
        };
        release(value);
        ok.then_some((point.x, point.y))
    }

    fn size_attr(element: AXUIElementRef, name: &str) -> Option<(f64, f64)> {
        let value = copy_attr(element, name);
        if value.is_null() {
            return None;
        }
        let mut size = CGSize::default();
        let ok = unsafe {
            AXValueGetValue(
                value as AXValueRef,
                AX_VALUE_TYPE_CGSIZE,
                &mut size as *mut CGSize as *mut c_void,
            )
        };
        release(value);
        ok.then_some((size.width, size.height))
    }

    fn children(element: AXUIElementRef) -> Vec<AXUIElementRef> {
        let array = copy_attr(element, "AXChildren");
        if array.is_null() {
            return Vec::new();
        }
        let count = unsafe { CFArrayGetCount(array as CFArrayRef) };
        let mut out = Vec::with_capacity(count.min(64) as usize);
        for index in 0..count {
            let child = unsafe { CFArrayGetValueAtIndex(array as CFArrayRef, index) };
            if !child.is_null() {
                out.push(child as AXUIElementRef);
            }
        }
        release(array);
        out
    }

    fn actions_for(role: &str) -> Option<&'static [&'static str]> {
        match role {
            "AXButton" | "AXCheckBox" | "AXRadioButton" | "AXMenuItem" | "AXLink"
            | "AXPopUpButton" | "AXTab" | "AXSwitch" => Some(&["press"]),
            "AXTextField" | "AXTextArea" | "AXComboBox" => Some(&["set_value", "press"]),
            "AXSlider" | "AXStepper" => Some(&["set_value"]),
            "AXStaticText" => Some(&[]),
            _ => None,
        }
    }

    fn display_role(role: &str) -> &str {
        role.strip_prefix("AX").unwrap_or(role)
    }

    struct Walk<'a> {
        lines: Vec<String>,
        nodes: &'a mut Vec<AxNode>,
        budget: usize,
    }

    impl Walk<'_> {
        fn visit(&mut self, element: AXUIElementRef, depth: usize) {
            if self.nodes.len() + self.lines.len() >= self.budget || depth > 14 {
                return;
            }
            let Some(role) = string_attr(element, "AXRole") else {
                return;
            };
            if let Some(actions) = actions_for(&role) {
                if role == "AXStaticText" && string_attr(element, "AXValue").is_none() {
                } else if bool_attr(element, "AXEnabled") || actions.is_empty() {
                    let title = string_attr(element, "AXTitle")
                        .or_else(|| string_attr(element, "AXDescription"))
                        .unwrap_or_default();
                    let value = string_attr(element, "AXValue").unwrap_or_default();
                    let (x, y) = point_attr(element, "AXPosition").unwrap_or((0.0, 0.0));
                    let (w, h) = size_attr(element, "AXSize").unwrap_or((0.0, 0.0));
                    let ref_id = self.nodes.len();
                    let mut line = format!(
                        "[{ref_id}] {} \"{title}\" @({x:.0},{y:.0}) {w:.0}x{h:.0}",
                        display_role(&role),
                    );
                    if !value.is_empty() && value != title {
                        line.push_str(&format!(" value=\"{value}\""));
                    }
                    if !actions.is_empty() {
                        line.push_str(&format!("  [{}]", actions.join(", ")));
                    }
                    unsafe { CFRetain(element as CFTypeRef) };
                    self.nodes.push(AxNode {
                        element: RawElement(element),
                        actions,
                    });
                    self.lines.push(line);
                }
            }
            for child in children(element) {
                self.visit(child, depth + 1);
            }
        }
    }

    fn focused_app_element() -> Result<(AXUIElementRef, i32), String> {
        let system = unsafe { AXUIElementCreateSystemWide() };
        if system.is_null() {
            return Err("AX system-wide element unavailable".into());
        }
        let app = match copy_attr_result(system, "AXFocusedApplication") {
            Ok(app) => app,
            Err(AX_ERROR_API_DISABLED) => {
                release(system as CFTypeRef);
                return Err(
                    "Accessibility API is disabled for this app (AXIsProcessTrusted may report a stale parent grant). Allow Misty in System Settings → Privacy & Security → Accessibility, then try again."
                        .into(),
                );
            }
            Err(_) => {
                release(system as CFTypeRef);
                return Err("no focused application".into());
            }
        };
        release(system as CFTypeRef);
        let mut pid: i32 = 0;
        let status = unsafe { AXUIElementGetPid(app as AXUIElementRef, &mut pid) };
        if status != AX_SUCCESS {
            release(app);
            return Err("cannot resolve focused application pid".into());
        }
        Ok((app as AXUIElementRef, pid))
    }

    pub fn app_state() -> Result<String, String> {
        let (app, _pid) = focused_app_element()?;
        let app_name = string_attr(app, "AXTitle").unwrap_or_else(|| "unknown app".into());
        let root = {
            let windows = copy_attr(app, "AXWindows");
            if windows.is_null() || unsafe { CFArrayGetCount(windows as CFArrayRef) } == 0 {
                app
            } else {
                let window = unsafe { CFArrayGetValueAtIndex(windows as CFArrayRef, 0) };
                release(windows);
                window as AXUIElementRef
            }
        };
        let window_title = if root == app {
            None
        } else {
            string_attr(root, "AXTitle")
        };
        let mut nodes: Vec<AxNode> = Vec::new();
        let mut walk = Walk {
            lines: Vec::new(),
            nodes: &mut nodes,
            budget: 400,
        };
        walk.visit(root, 0);
        let seq = STATE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
        let id = format!("s{seq}");
        let mut text = format!("state_id: {id}\n{app_name}");
        if let Some(title) = window_title {
            text.push_str(&format!(" — \"{title}\""));
        }
        text.push_str(&format!(" — {} elements\n", walk.lines.len()));
        if walk.lines.is_empty() {
            text.push_str("(no actionable elements exposed — fall back to screenshot)\n");
        } else {
            text.push_str(&walk.lines.join("\n"));
            text.push('\n');
        }
        text.push_str(
            "Pass state_id back with refs; a ref from an older state is refused. \
             Prefer press/set_value over pixel clicks when the target has a ref.",
        );
        *CURRENT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(AxState {
            id: id.clone(),
            nodes,
        });
        release(app as CFTypeRef);
        Ok(text)
    }

    fn resolve(
        state_id: &str,
        ref_id: usize,
    ) -> Result<(AXUIElementRef, &'static [&'static str]), String> {
        let guard = CURRENT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let state = guard
            .as_ref()
            .ok_or_else(|| "no accessibility state yet: call get_app_state first".to_string())?;
        if state.id != state_id {
            return Err(format!(
                "stale state '{state_id}' (current '{}'): call get_app_state again — the UI changed",
                state.id
            ));
        }
        let node = state
            .nodes
            .get(ref_id)
            .ok_or_else(|| format!("no element [{ref_id}] in state '{state_id}'"))?;
        let mut pid: i32 = 0;
        // SAFETY: the state keeps the element, and pid is writable.
        let status = unsafe { AXUIElementGetPid(node.element.0, &mut pid) };
        if status != AX_SUCCESS || u32::try_from(pid) == Ok(std::process::id()) {
            return Err(
                "that element is in one of Misty's own windows, which agents can't control".into(),
            );
        }
        Ok((node.element.0, node.actions))
    }

    pub fn press(state_id: &str, ref_id: usize) -> Result<String, String> {
        let (element, actions) = resolve(state_id, ref_id)?;
        if !actions.contains(&"press") {
            return Err(format!(
                "element [{ref_id}] does not support press (supports: {})",
                actions.join(", ")
            ));
        }
        let (cx, cy) = match (
            point_attr(element, "AXPosition"),
            size_attr(element, "AXSize"),
        ) {
            (Some((x, y)), Some((w, h))) => (x + w / 2.0, y + h / 2.0),
            _ => (0.0, 0.0),
        };
        let action = cfstring("AXPress");
        let status = unsafe { AXUIElementPerformAction(element, action) };
        release(action as CFTypeRef);
        if status != AX_SUCCESS {
            return Err(format!(
                "AXPress failed (error {status}); fall back to a pixel click"
            ));
        }
        super::super::driver::notify_cursor(cx as i32, cy as i32);
        Ok(format!(
            "Pressed element [{ref_id}] (center {cx:.0},{cy:.0})."
        ))
    }

    pub fn set_value(state_id: &str, ref_id: usize, value: &str) -> Result<String, String> {
        let (element, actions) = resolve(state_id, ref_id)?;
        if !actions.contains(&"set_value") {
            return Err(format!(
                "element [{ref_id}] does not support set_value (supports: {})",
                actions.join(", ")
            ));
        }
        let attr = cfstring("AXValue");
        let cf_value = cfstring(value);
        let status = unsafe { AXUIElementSetAttributeValue(element, attr, cf_value as CFTypeRef) };
        release(attr as CFTypeRef);
        release(cf_value as CFTypeRef);
        if status != AX_SUCCESS {
            return Err(format!(
                "set_value failed (error {status}); fall back to click + type_text"
            ));
        }
        Ok(format!(
            "Set element [{ref_id}] value ({} chars).",
            value.chars().count()
        ))
    }

    const TYPED_INTO: [&str; 4] = ["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"];

    fn own_name(element: AXUIElementRef) -> Option<String> {
        string_attr(element, "AXTitle")
            .or_else(|| string_attr(element, "AXDescription"))
            .or_else(|| {
                (string_attr(element, "AXRole").as_deref() == Some("AXStaticText"))
                    .then(|| string_attr(element, "AXValue"))
                    .flatten()
            })
    }

    /// What a press on an element would press. A text or picture inside a button has the button's name. None for a field
    /// to type in, which a press only focuses.
    fn pressed_name(element: AXUIElementRef) -> Option<String> {
        const MOST_PARENTS: usize = 3;
        let mut names = Vec::new();
        let mut parent: Option<RawElement> = None;
        for _ in 0..=MOST_PARENTS {
            let at = parent.as_ref().map_or(element, |parent| parent.0);
            let role = string_attr(at, "AXRole").unwrap_or_default();
            if TYPED_INTO.contains(&role.as_str()) {
                return None;
            }
            let name = own_name(at);
            if actions_for(&role).is_some_and(|actions| actions.contains(&"press")) {
                return name.or_else(|| names.into_iter().next());
            }
            names.extend(name);
            let above = copy_attr(at, "AXParent");
            if above.is_null() {
                break;
            }
            parent = Some(RawElement(above as AXUIElementRef));
        }
        names.into_iter().next()
    }

    pub fn name_of(state_id: &str, ref_id: usize) -> Option<String> {
        pressed_name(resolve(state_id, ref_id).ok()?.0)
    }

    pub fn name_at_point(x: f64, y: f64) -> Option<String> {
        let (element, _) = element_at_point(x, y)?;
        pressed_name(element.0 .0)
    }

    /// The field that has the keyboard, by its name or the hint in it.
    pub fn focused_field() -> Option<String> {
        let system = unsafe { AXUIElementCreateSystemWide() };
        if system.is_null() {
            return None;
        }
        let focused = copy_attr(system, "AXFocusedUIElement");
        release(system as CFTypeRef);
        if focused.is_null() {
            return None;
        }
        let field = RawElement(focused as AXUIElementRef);
        let said: Vec<String> = ["AXTitle", "AXDescription", "AXPlaceholderValue"]
            .iter()
            .filter_map(|name| string_attr(field.0, name))
            .collect();
        (!said.is_empty()).then(|| said.join(" "))
    }

    pub struct StickyElementRef(RawElement);

    pub fn element_at_point(x: f64, y: f64) -> Option<(StickyElementRef, (f64, f64, f64, f64))> {
        let system = unsafe { AXUIElementCreateSystemWide() };
        if system.is_null() {
            return None;
        }
        let mut hit: AXUIElementRef = std::ptr::null_mut();
        let status =
            unsafe { AXUIElementCopyElementAtPosition(system, x as f32, y as f32, &mut hit) };
        release(system as CFTypeRef);
        if status != AX_SUCCESS || hit.is_null() {
            return None;
        }
        let elem = RawElement(hit);
        let (px, py) = point_attr(elem.0, "AXPosition")?;
        let (pw, ph) = size_attr(elem.0, "AXSize")?;
        Some((StickyElementRef(elem), (px, py, pw, ph)))
    }

    pub fn element_bounds(handle: &StickyElementRef) -> Option<(f64, f64, f64, f64)> {
        let (px, py) = point_attr(handle.0 .0, "AXPosition")?;
        let (pw, ph) = size_attr(handle.0 .0, "AXSize")?;
        if pw <= 0.0 || ph <= 0.0 {
            return None;
        }
        Some((px, py, pw, ph))
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use windows::core::BSTR;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
        IUIAutomationValuePattern, TreeScope_Descendants, UIA_EditControlTypeId,
        UIA_InvokePatternId, UIA_ValuePatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    pub struct StickyElementRef(String);

    struct CachedNode {
        runtime_id: String,
        rect: (i32, i32, i32, i32),
        name: String,
    }

    struct UiaState {
        id: String,
        nodes: Vec<CachedNode>,
    }

    static STATE_SEQ: AtomicU64 = AtomicU64::new(0);
    static CURRENT: Mutex<Option<UiaState>> = Mutex::new(None);

    fn with_uia<T>(f: impl FnOnce(&IUIAutomation) -> Result<T, String>) -> Result<T, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("UIAutomation init failed: {e}"))?;
            f(&uia)
        }
    }

    fn runtime_id_str(el: &IUIAutomationElement) -> String {
        unsafe {
            el.GetRuntimeId()
                .ok()
                .and_then(|sa| {
                    if sa.is_null() {
                        return None;
                    }
                    let mut out = String::new();
                    let lb = windows::Win32::System::Ole::SafeArrayGetLBound(sa, 1).ok()?;
                    let ub = windows::Win32::System::Ole::SafeArrayGetUBound(sa, 1).ok()?;
                    for i in lb..=ub {
                        let mut val: i32 = 0;
                        if windows::Win32::System::Ole::SafeArrayGetElement(
                            sa,
                            &i,
                            &mut val as *mut i32 as _,
                        )
                        .is_ok()
                        {
                            if !out.is_empty() {
                                out.push('.');
                            }
                            out.push_str(&val.to_string());
                        }
                    }
                    Some(out)
                })
                .unwrap_or_default()
        }
    }

    fn find_by_runtime_id(
        uia: &IUIAutomation,
        target: &str,
    ) -> Result<IUIAutomationElement, String> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err("No active foreground window.".into());
        }
        let root = unsafe { uia.ElementFromHandle(hwnd) }.map_err(|e| format!("UIA root: {e}"))?;
        if runtime_id_str(&root) == target {
            return Ok(root);
        }
        let cond = unsafe { uia.CreateTrueCondition() }.map_err(|e| e.to_string())?;
        let all = unsafe { root.FindAll(TreeScope_Descendants, &cond) }
            .map_err(|e| format!("UIA FindAll: {e}"))?;
        let len = unsafe { all.Length() }.unwrap_or(0).min(400);
        for i in 0..len {
            if let Ok(el) = unsafe { all.GetElement(i) } {
                if runtime_id_str(&el) == target {
                    return Ok(el);
                }
            }
        }
        Err("Accessibility element is no longer present.".into())
    }

    pub fn app_state() -> Result<String, String> {
        with_uia(|uia| {
            let hwnd = unsafe { GetForegroundWindow() };
            if hwnd.0.is_null() {
                return Err("No active foreground window.".into());
            }
            let root =
                unsafe { uia.ElementFromHandle(hwnd) }.map_err(|e| format!("UIA root: {e}"))?;
            let cond = unsafe { uia.CreateTrueCondition() }.map_err(|e| e.to_string())?;
            let all = unsafe { root.FindAll(TreeScope_Descendants, &cond) }
                .map_err(|e| format!("UIA FindAll: {e}"))?;
            let len = unsafe { all.Length() }.unwrap_or(0).min(180);
            let seq = STATE_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
            let state_id = format!("s{seq}");
            let mut lines = vec![format!(
                "state_id: {state_id}  (Windows UIAutomation — pass to press_element / set_element_value)"
            )];
            let mut nodes = Vec::new();
            for i in 0..len {
                let Ok(el) = (unsafe { all.GetElement(i) }) else {
                    continue;
                };
                let Ok(rect) = (unsafe { el.CurrentBoundingRectangle() }) else {
                    continue;
                };
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if w <= 2 || h <= 2 {
                    continue;
                }
                let name = unsafe { el.CurrentName() }
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let rid = runtime_id_str(&el);
                if name.trim().is_empty() && rid.is_empty() {
                    continue;
                }
                let ref_id = nodes.len();
                lines.push(format!(
                    "[{ref_id}] \"{}\" @ ({},{}) {}x{}",
                    name.trim().chars().take(60).collect::<String>(),
                    rect.left,
                    rect.top,
                    w,
                    h
                ));
                nodes.push(CachedNode {
                    runtime_id: rid,
                    rect: (rect.left, rect.top, w, h),
                    name,
                });
                if nodes.len() >= 120 {
                    break;
                }
            }
            *CURRENT.lock().unwrap_or_else(|p| p.into_inner()) = Some(UiaState {
                id: state_id,
                nodes,
            });
            Ok(lines.join("\n"))
        })
    }

    pub fn press(state_id: &str, ref_id: usize) -> Result<String, String> {
        let (rid, (x, y, w, h), label) = {
            let guard = CURRENT.lock().unwrap_or_else(|p| p.into_inner());
            let st = guard
                .as_ref()
                .ok_or("No UIA state cached; call get_app_state first.")?;
            if st.id != state_id {
                return Err(format!("Stale state_id {state_id}; current is {}.", st.id));
            }
            let node = st.nodes.get(ref_id).ok_or("Element ref out of range.")?;
            (node.runtime_id.clone(), node.rect, node.name.clone())
        };
        with_uia(|uia| {
            super::super::own_windows::not_in_front()?;
            let el = find_by_runtime_id(uia, &rid)?;
            let inv: IUIAutomationInvokePattern =
                unsafe { el.GetCurrentPatternAs(UIA_InvokePatternId) }
                    .map_err(|_| format!("Element [{ref_id}] does not support Invoke."))?;
            unsafe { inv.Invoke() }.map_err(|e| format!("Invoke failed: {e}"))?;
            let cx = x + w / 2;
            let cy = y + h / 2;
            super::super::driver::notify_cursor(cx, cy);
            Ok(format!(
                "Pressed element [{ref_id}] \"{label}\" ({cx},{cy})."
            ))
        })
    }

    pub fn set_value(state_id: &str, ref_id: usize, value: &str) -> Result<String, String> {
        let rid = {
            let guard = CURRENT.lock().unwrap_or_else(|p| p.into_inner());
            let st = guard
                .as_ref()
                .ok_or("No UIA state cached; call get_app_state first.")?;
            if st.id != state_id {
                return Err(format!("Stale state_id {state_id}; current is {}.", st.id));
            }
            st.nodes
                .get(ref_id)
                .ok_or("Element ref out of range.")?
                .runtime_id
                .clone()
        };
        with_uia(|uia| {
            super::super::own_windows::not_in_front()?;
            let el = find_by_runtime_id(uia, &rid)?;
            let vp: IUIAutomationValuePattern =
                unsafe { el.GetCurrentPatternAs(UIA_ValuePatternId) }
                    .map_err(|_| format!("Element [{ref_id}] does not support Value pattern."))?;
            unsafe { vp.SetValue(&BSTR::from(value)) }
                .map_err(|e| format!("SetValue failed: {e}"))?;
            Ok(format!(
                "Set element [{ref_id}] value ({} chars).",
                value.chars().count()
            ))
        })
    }

    fn name(element: &IUIAutomationElement) -> Option<String> {
        unsafe { element.CurrentName() }
            .ok()
            .map(|name| name.to_string().trim().to_owned())
            .filter(|name| !name.is_empty())
    }

    pub fn name_of(state_id: &str, ref_id: usize) -> Option<String> {
        let guard = CURRENT.lock().unwrap_or_else(|p| p.into_inner());
        let state = guard.as_ref().filter(|state| state.id == state_id)?;
        state.nodes.get(ref_id).map(|node| node.name.clone())
    }

    /// The name of what a press there would press. None for a field to type in, which a press only focuses.
    pub fn name_at_point(x: f64, y: f64) -> Option<String> {
        with_uia(|uia| {
            let el = unsafe {
                uia.ElementFromPoint(POINT {
                    x: x.round() as i32,
                    y: y.round() as i32,
                })
            }
            .map_err(|e| e.to_string())?;
            if unsafe { el.CurrentControlType() }.is_ok_and(|kind| kind == UIA_EditControlTypeId) {
                return Ok(None);
            }
            Ok(name(&el))
        })
        .ok()
        .flatten()
    }

    /// The field that has the keyboard, by its name.
    pub fn focused_field() -> Option<String> {
        with_uia(|uia| {
            let el = unsafe { uia.GetFocusedElement() }.map_err(|e| e.to_string())?;
            Ok(name(&el))
        })
        .ok()
        .flatten()
    }

    pub fn element_at_point(x: f64, y: f64) -> Option<(StickyElementRef, (f64, f64, f64, f64))> {
        with_uia(|uia| {
            let el = unsafe {
                uia.ElementFromPoint(POINT {
                    x: x.round() as i32,
                    y: y.round() as i32,
                })
            }
            .map_err(|e| e.to_string())?;
            let rid = runtime_id_str(&el);
            if rid.is_empty() {
                return Err("empty runtime id".into());
            }
            let r = unsafe { el.CurrentBoundingRectangle() }.map_err(|e| e.to_string())?;
            Ok((
                StickyElementRef(rid),
                (
                    f64::from(r.left),
                    f64::from(r.top),
                    f64::from((r.right - r.left).max(1)),
                    f64::from((r.bottom - r.top).max(1)),
                ),
            ))
        })
        .ok()
    }

    pub fn element_bounds(handle: &StickyElementRef) -> Option<(f64, f64, f64, f64)> {
        with_uia(|uia| {
            let el = find_by_runtime_id(uia, &handle.0)?;
            let r = unsafe { el.CurrentBoundingRectangle() }.map_err(|e| e.to_string())?;
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w <= 0 || h <= 0 {
                return Err("empty bounds".into());
            }
            Ok((
                f64::from(r.left),
                f64::from(r.top),
                f64::from(w),
                f64::from(h),
            ))
        })
        .ok()
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    pub struct StickyElementRef;
    fn unsupported() -> String {
        "accessibility-tree state is macOS/Windows only; use screenshot + pixel actions on this platform"
            .into()
    }
    pub fn app_state() -> Result<String, String> {
        Err(unsupported())
    }
    pub fn press(_state_id: &str, _ref_id: usize) -> Result<String, String> {
        Err(unsupported())
    }
    pub fn set_value(_state_id: &str, _ref_id: usize, _value: &str) -> Result<String, String> {
        Err(unsupported())
    }
    pub fn name_of(_state_id: &str, _ref_id: usize) -> Option<String> {
        None
    }
    pub fn name_at_point(_x: f64, _y: f64) -> Option<String> {
        None
    }
    pub fn focused_field() -> Option<String> {
        None
    }
    pub fn element_at_point(_x: f64, _y: f64) -> Option<(StickyElementRef, (f64, f64, f64, f64))> {
        None
    }
    pub fn element_bounds(_handle: &StickyElementRef) -> Option<(f64, f64, f64, f64)> {
        None
    }
}

pub use imp::{
    app_state, element_at_point, element_bounds, focused_field, name_at_point, name_of, press,
    set_value, StickyElementRef,
};
