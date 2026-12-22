use crate::browser::*;

/// Where a page waits before its pane places it.
pub(in crate::browser) const PARKED_POSITION: LogicalPosition<f64> =
    LogicalPosition::new(-32_000.0, -32_000.0);

pub(in crate::browser) fn logical_bounds(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    (
        LogicalPosition::new(x.max(0.0), y.max(0.0)),
        LogicalSize::new(width.max(1.0), height.max(1.0)),
    )
}
