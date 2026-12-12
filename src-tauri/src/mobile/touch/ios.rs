use super::{report_app_state, update_frame, Frame, Haptic};
use block2::RcBlock;
use objc2::{
    define_class, ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, Imp, ProtocolObject, Sel},
    sel, MainThreadMarker, MainThreadOnly,
};
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_foundation::{
    NSDictionary, NSNotification, NSNotificationCenter, NSNotificationName, NSObject,
    NSObjectProtocol, NSOperationQueue, NSString, NSValue, NSURL,
};
use objc2_ui_kit::{
    UIApplication, UIApplicationDidBecomeActiveNotification,
    UIApplicationWillResignActiveNotification, UIImpactFeedbackGenerator, UIImpactFeedbackStyle,
    UIKeyboardDidChangeFrameNotification, UIKeyboardDidShowNotification,
    UIKeyboardFrameEndUserInfoKey, UIKeyboardWillChangeFrameNotification,
    UIKeyboardWillHideNotification, UINotificationFeedbackGenerator, UINotificationFeedbackType,
    UIResponder, UIScrollView, UIScrollViewContentInsetAdjustmentBehavior,
    UISelectionFeedbackGenerator, UIUserInterfaceStyle, UIView, UIViewAutoresizing,
};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, CStr},
    ptr::NonNull,
    sync::Once,
};

define_class!(
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MistyFrameProbe"]
    struct FrameProbe;

    impl FrameProbe {
        #[unsafe(method(safeAreaInsetsDidChange))]
        fn safe_area_insets_did_change(&self) {
            let _: () = unsafe { msg_send![super(self), safeAreaInsetsDidChange] };
            report_insets(self);
        }

        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            let _: () = unsafe { msg_send![super(self), layoutSubviews] };
            report_insets(self);
        }
    }
);

thread_local! {
    static PROBE: RefCell<Option<Retained<FrameProbe>>> = const { RefCell::new(None) };
    static SCROLL: RefCell<Option<Retained<UIScrollView>>> = const { RefCell::new(None) };
    static OBSERVERS: RefCell<Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>> = const { RefCell::new(Vec::new()) };
    static THEME_DARK: Cell<Option<bool>> = const { Cell::new(None) };
}

fn report_insets(view: &UIView) {
    let insets = view.safeAreaInsets();
    update_frame(|frame| {
        frame.top = insets.top;
        frame.right = insets.right;
        frame.bottom = insets.bottom;
        frame.left = insets.left;
    });
}

fn keyboard_overlap(view: &UIView, note: &NSNotification) -> f64 {
    let Some(info) = note.userInfo() else {
        return 0.0;
    };
    let value: Option<Retained<NSValue>> =
        unsafe { msg_send![&*info, objectForKey: UIKeyboardFrameEndUserInfoKey] };
    let Some(value) = value else { return 0.0 };
    let end: CGRect = unsafe { msg_send![&*value, CGRectValue] };
    let Some(window) = view.window() else {
        return 0.0;
    };
    let screen: Option<Retained<AnyObject>> = unsafe { msg_send![&*window, screen] };
    let Some(screen) = screen else { return 0.0 };
    let space: Retained<AnyObject> = unsafe { msg_send![&*screen, coordinateSpace] };
    let local: CGRect = unsafe { msg_send![view, convertRect: end, fromCoordinateSpace: &*space] };
    let bounds = view.bounds();
    let bottom = bounds.origin.y + bounds.size.height;
    (bottom - local.origin.y).clamp(0.0, local.size.height.max(0.0))
}

fn observe(name: &NSNotificationName, react: impl Fn(&NSNotification) + 'static) {
    let center = NSNotificationCenter::defaultCenter();
    let queue = NSOperationQueue::mainQueue();
    let block = RcBlock::new(move |note: NonNull<NSNotification>| react(unsafe { note.as_ref() }));
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&queue), &block)
    };
    OBSERVERS.with_borrow_mut(|observers| observers.push(token));
}

fn pin_page() {
    SCROLL.with_borrow(|scroll| {
        if let Some(scroll) = scroll.as_deref() {
            scroll.setContentOffset(CGPoint::new(0.0, 0.0));
        }
    });
}

fn observe_window() {
    observe(unsafe { UIKeyboardWillChangeFrameNotification }, |note| {
        let height = PROBE.with_borrow(|probe| {
            probe
                .as_deref()
                .map(|probe| keyboard_overlap(probe, note))
                .unwrap_or(0.0)
        });
        update_frame(|frame| frame.keyboard = height);
    });
    observe(unsafe { UIKeyboardWillHideNotification }, |_| {
        update_frame(|frame| frame.keyboard = 0.0);
    });
    observe(unsafe { UIKeyboardDidShowNotification }, |_| pin_page());
    observe(unsafe { UIKeyboardDidChangeFrameNotification }, |_| {
        pin_page()
    });
    observe(unsafe { UIApplicationDidBecomeActiveNotification }, |_| {
        report_app_state(true)
    });
    observe(unsafe { UIApplicationWillResignActiveNotification }, |_| {
        report_app_state(false)
    });
}

unsafe extern "C-unwind" fn no_input_accessory(_this: *mut AnyObject, _cmd: Sel) -> *mut AnyObject {
    std::ptr::null_mut()
}

fn class_name(object: &AnyObject) -> String {
    let class = unsafe { ffi::object_getClass(object) };
    if class.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ffi::class_getName(class)) }
        .to_string_lossy()
        .into_owned()
}

fn hide_input_accessory(scroll: &UIScrollView) {
    static HIDDEN: Once = Once::new();
    let content = scroll
        .subviews()
        .into_iter()
        .find(|view| class_name(view).starts_with("WKContentView"));
    let Some(content) = content else { return };
    HIDDEN.call_once(|| unsafe {
        let class = ffi::object_getClass(Retained::as_ptr(&content).cast()) as *mut AnyClass;
        let imp: Imp = std::mem::transmute(
            no_input_accessory
                as unsafe extern "C-unwind" fn(*mut AnyObject, Sel) -> *mut AnyObject,
        );
        ffi::class_replaceMethod(class, sel!(inputAccessoryView), imp, c"@@:".as_ptr());
    });
}

fn apply_theme(view: &UIView, dark: bool) {
    let Some(window) = view.window() else { return };
    let style = if dark {
        UIUserInterfaceStyle::Dark
    } else {
        UIUserInterfaceStyle::Light
    };
    window.setOverrideUserInterfaceStyle(style);
    if let Some(controller) = window.rootViewController() {
        controller.setNeedsStatusBarAppearanceUpdate();
    }
}

pub unsafe fn attach(webview: *mut c_void) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(webview) = (unsafe { (webview as *const UIView).as_ref() }) else {
        return;
    };
    let _: () = unsafe { msg_send![webview, setAllowsBackForwardNavigationGestures: false] };
    let _: () = unsafe { msg_send![webview, setAllowsLinkPreview: false] };
    let scroll: Option<Retained<UIScrollView>> = unsafe { msg_send![webview, scrollView] };
    if let Some(scroll) = scroll {
        scroll.setBounces(false);
        scroll.setAlwaysBounceVertical(false);
        scroll.setAlwaysBounceHorizontal(false);
        scroll.setBouncesZoom(false);
        scroll.setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
        scroll.setScrollEnabled(false);
        scroll.setContentOffset(CGPoint::new(0.0, 0.0));
        if let Some(pinch) = scroll.pinchGestureRecognizer() {
            pinch.setEnabled(false);
        }
        hide_input_accessory(&scroll);
        SCROLL.set(Some(scroll));
    }
    if PROBE.with_borrow(Option::is_some) {
        return;
    }
    let host = webview.superview();
    let host: &UIView = host.as_deref().unwrap_or(webview);
    let probe: Retained<FrameProbe> =
        unsafe { msg_send![FrameProbe::alloc(mtm), initWithFrame: host.bounds()] };
    probe.setAutoresizingMask(
        UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight,
    );
    probe.setUserInteractionEnabled(false);
    host.insertSubview_atIndex(&probe, 0);
    report_insets(&probe);
    if let Some(dark) = THEME_DARK.get() {
        apply_theme(&probe, dark);
    }
    PROBE.set(Some(probe));
    observe_window();
}

pub fn set_theme(dark: bool) {
    THEME_DARK.set(Some(dark));
    PROBE.with_borrow(|probe| {
        if let Some(probe) = probe.as_deref() {
            apply_theme(probe, dark);
        }
    });
}

thread_local! {
    static IMPACTS: RefCell<Vec<(UIImpactFeedbackStyle, Retained<UIImpactFeedbackGenerator>)>> = const { RefCell::new(Vec::new()) };
    static SELECTION: RefCell<Option<Retained<UISelectionFeedbackGenerator>>> = const { RefCell::new(None) };
    static NOTIFICATION: RefCell<Option<Retained<UINotificationFeedbackGenerator>>> = const { RefCell::new(None) };
}

fn with_impact(
    mtm: MainThreadMarker,
    style: UIImpactFeedbackStyle,
    act: impl FnOnce(&UIImpactFeedbackGenerator),
) {
    IMPACTS.with_borrow_mut(|impacts| {
        let index = match impacts.iter().position(|(known, _)| *known == style) {
            Some(index) => index,
            None => {
                #[allow(deprecated)]
                let generator = UIImpactFeedbackGenerator::initWithStyle(
                    UIImpactFeedbackGenerator::alloc(mtm),
                    style,
                );
                impacts.push((style, generator));
                impacts.len() - 1
            }
        };
        act(&impacts[index].1);
    });
}

fn with_selection(mtm: MainThreadMarker, act: impl FnOnce(&UISelectionFeedbackGenerator)) {
    SELECTION.with_borrow_mut(|generator| {
        act(generator.get_or_insert_with(|| UISelectionFeedbackGenerator::new(mtm)));
    });
}

fn with_notification(mtm: MainThreadMarker, act: impl FnOnce(&UINotificationFeedbackGenerator)) {
    NOTIFICATION.with_borrow_mut(|generator| {
        act(generator.get_or_insert_with(|| UINotificationFeedbackGenerator::new(mtm)));
    });
}

enum Feedback {
    Impact(UIImpactFeedbackStyle),
    Selection,
    Notification(UINotificationFeedbackType),
    Nothing,
}

fn feedback(kind: Haptic) -> Feedback {
    match kind {
        Haptic::Detent => Feedback::Selection,
        Haptic::Threshold | Haptic::Lift | Haptic::DragStart => {
            Feedback::Impact(UIImpactFeedbackStyle::Medium)
        }
        Haptic::ToggleOn | Haptic::ToggleOff => Feedback::Impact(UIImpactFeedbackStyle::Light),
        Haptic::ThresholdOff => Feedback::Nothing,
        Haptic::Success => Feedback::Notification(UINotificationFeedbackType::Success),
        Haptic::Warning => Feedback::Notification(UINotificationFeedbackType::Warning),
        Haptic::Error => Feedback::Notification(UINotificationFeedbackType::Error),
    }
}

pub fn haptic(kind: Haptic) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    match feedback(kind) {
        Feedback::Impact(style) => with_impact(mtm, style, |generator| generator.impactOccurred()),
        Feedback::Selection => with_selection(mtm, |generator| generator.selectionChanged()),
        Feedback::Notification(kind) => {
            with_notification(mtm, |generator| generator.notificationOccurred(kind))
        }
        Feedback::Nothing => {}
    }
}

pub fn prepare_haptic(kind: Haptic) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    match feedback(kind) {
        Feedback::Impact(style) => with_impact(mtm, style, |generator| generator.prepare()),
        Feedback::Selection => with_selection(mtm, |generator| generator.prepare()),
        Feedback::Notification(_) => with_notification(mtm, |generator| generator.prepare()),
        Feedback::Nothing => {}
    }
}

pub fn initial_frame(_frame: &mut Frame) {}

pub fn scrollers() {}

pub fn open_url(url: &str, opened: tokio::sync::oneshot::Sender<bool>) {
    let Some(mtm) = MainThreadMarker::new() else {
        let _ = opened.send(false);
        return;
    };
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        let _ = opened.send(false);
        return;
    };
    let opened = RefCell::new(Some(opened));
    let done = RcBlock::new(move |success: Bool| {
        if let Some(opened) = opened.borrow_mut().take() {
            let _ = opened.send(success.as_bool());
        }
    });
    let options = NSDictionary::new();
    unsafe {
        UIApplication::sharedApplication(mtm).openURL_options_completionHandler(
            &url,
            &options,
            Some(&done),
        );
    }
}
