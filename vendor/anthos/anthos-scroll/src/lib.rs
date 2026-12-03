//! Smooth scrolling and synchronized multi-pane scroll groups for Anthos.

mod scroll;
mod sync;

pub use scroll::{
    compute_intelligent_turn_scroll_y, schedule_overscroll_tick, SmoothScrollState,
    SmoothScrollViewport, StretchLayer, StretchOverscroll,
};
pub use sync::{scroll_sync_probe, ScrollSyncGroup, ScrollSyncMode, ScrollSyncProbe};
