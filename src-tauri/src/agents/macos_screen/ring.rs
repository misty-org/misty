use block2::RcBlock;
use objc2_app_kit::{NSAnimatablePropertyContainer, NSAnimationContext, NSView};

pub(super) fn fade_in<T: NSAnimatablePropertyContainer + AlphaTarget + objc2::Message>(
    target: &T,
    alpha: f64,
) {
    target.set_alpha(0.0);
    let animated = target.animator();
    let changes = RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
        unsafe { context.as_ref() }.setDuration(0.2);
        animated.set_alpha(alpha);
    });
    NSAnimationContext::runAnimationGroup(&changes);
}

pub(super) trait AlphaTarget {
    fn set_alpha(&self, alpha: f64);
}
impl AlphaTarget for NSView {
    fn set_alpha(&self, alpha: f64) {
        self.setAlphaValue(alpha);
    }
}
