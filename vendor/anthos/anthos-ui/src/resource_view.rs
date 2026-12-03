//! Declarative async boundary component (`ResourceView`) backed by [`AsyncResource<T>`].

use std::sync::Arc;

use anthos_base::AsyncResource;
use anthos_core::{refine_style, ActiveTheme, ControlSize};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::{child_id, slot_id};
use gpui::{
    div, prelude::*, px, relative, AnyElement, App, ElementId, FontWeight, IntoElement, RenderOnce,
    SharedString, StyleRefinement, Styled, Window,
};

use crate::button::{Button, ButtonVariant};
use crate::empty::EmptyState;
use crate::skeleton::Skeleton;
use crate::spinner::{Spinner, SpinnerSize};
use crate::typography::Text;

type ReadyRenderFn<T> = Box<dyn FnOnce(&T, &mut Window, &mut App) -> AnyElement + 'static>;
type EmptyPredFn<T> = Box<dyn FnOnce(&T) -> bool + 'static>;

/// Declarative container that turns an [`AsyncResource<T>`] into consistent
/// `Skeleton` loading placeholders, preserved `Reloading` banners, `EmptyState`,
/// and retryable error surfaces without boilerplate `match` blocks.
#[derive(IntoElement)]
pub struct ResourceView<T: 'static> {
    id: ElementId,
    resource: AsyncResource<T>,
    style: StyleRefinement,
    skeleton_rows: usize,
    loading_label: Option<SharedString>,
    empty_title: SharedString,
    empty_description: Option<SharedString>,
    empty_icon: Lucide,
    error_title: SharedString,
    retry_label: SharedString,
    empty_when: Option<EmptyPredFn<T>>,
    on_retry: Option<Arc<dyn Fn(&mut Window, &mut App) + 'static>>,
    render_ready: Option<ReadyRenderFn<T>>,
}

impl<T: 'static> ResourceView<T> {
    pub fn new(id: impl Into<ElementId>, resource: &AsyncResource<T>) -> Self
    where
        T: Clone,
    {
        Self {
            id: id.into(),
            resource: resource.clone(),
            style: StyleRefinement::default(),
            skeleton_rows: 3,
            loading_label: None,
            empty_title: SharedString::new_static("Nothing here yet"),
            empty_description: None,
            empty_icon: Lucide::Inbox,
            error_title: SharedString::new_static("Unable to load data"),
            retry_label: SharedString::new_static("Retry"),
            empty_when: None,
            on_retry: None,
            render_ready: None,
        }
    }

    pub fn skeleton_rows(mut self, rows: usize) -> Self {
        self.skeleton_rows = rows.clamp(1, 8);
        self
    }

    pub fn loading_label(mut self, label: impl Into<SharedString>) -> Self {
        self.loading_label = Some(label.into());
        self
    }

    pub fn empty_title(mut self, title: impl Into<SharedString>) -> Self {
        self.empty_title = title.into();
        self
    }

    pub fn empty_description(mut self, desc: impl Into<SharedString>) -> Self {
        self.empty_description = Some(desc.into());
        self
    }

    pub fn empty_icon(mut self, icon: Lucide) -> Self {
        self.empty_icon = icon;
        self
    }

    pub fn error_title(mut self, title: impl Into<SharedString>) -> Self {
        self.error_title = title.into();
        self
    }

    pub fn retry_label(mut self, label: impl Into<SharedString>) -> Self {
        self.retry_label = label.into();
        self
    }

    /// Treats a `Ready(value)` matching `pred(value) == true` as empty and displays `EmptyState`.
    pub fn empty_when(mut self, pred: impl FnOnce(&T) -> bool + 'static) -> Self {
        self.empty_when = Some(Box::new(pred));
        self
    }

    pub fn on_retry(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Arc::new(handler));
        self
    }

    pub fn when_ready(
        mut self,
        render: impl FnOnce(&T, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.render_ready = Some(Box::new(render));
        self
    }
}

impl<T: 'static> Styled for ResourceView<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<T: 'static> RenderOnce for ResourceView<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let style = self.style;
        let id = self.id;

        let body: AnyElement = match &self.resource {
            AsyncResource::Idle | AsyncResource::Loading => {
                let mut col = div().w_full().min_w_0().flex().flex_col().gap_2p5();
                if let Some(lbl) = self.loading_label {
                    col = col.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(Spinner::new(slot_id(&id, "spin")).size(SpinnerSize::Sm))
                            .child(lbl),
                    );
                }
                for row in 0..self.skeleton_rows {
                    let width_pct = match row % 3 {
                        0 => relative(0.92),
                        1 => relative(0.76),
                        _ => relative(0.58),
                    };
                    col = col.child(
                        div()
                            .w(width_pct)
                            .child(Skeleton::new(child_id(&id, "skel", row)).h(px(18.0))),
                    );
                }
                col.into_any_element()
            }
            AsyncResource::Failed(err_msg) => {
                let retry_cb = self.on_retry;
                let retry_btn = retry_cb.map(|cb| {
                    Button::new(slot_id(&id, "retry"), self.retry_label)
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Outline)
                        .icon(Lucide::RefreshCw)
                        .on_click(move |_, win, app| cb(win, app))
                });
                div()
                    .w_full()
                    .min_w_0()
                    .p_4()
                    .rounded(theme.radius_lg())
                    .border_1()
                    .border_color(theme.destructive.opacity(0.45))
                    .bg(theme.destructive.opacity(if theme.is_dark { 0.12 } else { 0.06 }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_start()
                            .gap_3()
                            .child(
                                Icon::new(Lucide::AlertCircle)
                                    .size(px(16.0))
                                    .color(theme.destructive),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(Text::body(self.error_title).weight(FontWeight::SEMIBOLD))
                                    .child(Text::body_sm(err_msg.clone()).muted()),
                            ),
                    )
                    .children(retry_btn)
                    .into_any_element()
            }
            AsyncResource::Ready(val) | AsyncResource::Reloading(val) => {
                let is_reloading = matches!(self.resource, AsyncResource::Reloading(_));
                let is_empty = self.empty_when.is_some_and(|pred| pred(val));
                let inner = if is_empty {
                    let mut empty = EmptyState::new(self.empty_title)
                        .id(slot_id(&id, "empty"))
                        .icon(self.empty_icon);
                    if let Some(desc) = self.empty_description {
                        empty = empty.description(desc);
                    }
                    if let Some(cb) = self.on_retry {
                        empty = empty.action(
                            Button::new(slot_id(&id, "empty-retry"), self.retry_label)
                                .size(ControlSize::Sm)
                                .variant(ButtonVariant::Outline)
                                .on_click(move |_, win, app| cb(win, app)),
                        );
                    }
                    empty.into_any_element()
                } else if let Some(render_fn) = self.render_ready {
                    render_fn(val, window, cx)
                } else {
                    div().into_any_element()
                };

                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(is_reloading, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(Spinner::new(slot_id(&id, "reloading")).size(SpinnerSize::Sm))
                                .child("Refreshing..."),
                        )
                    })
                    .child(inner)
                    .into_any_element()
            }
        };

        refine_style(div().id(id).w_full().min_w_0().child(body), &style)
    }
}
