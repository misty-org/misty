use objc2_application_services::AXIsProcessTrusted;

pub(crate) fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}
