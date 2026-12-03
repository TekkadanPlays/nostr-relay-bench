//! Declarative managed background & timer subscriptions (`Subscription<M>`) for [`crate::ComponentView`].
//!
//! Subscriptions reconcile cleanly after every state update by string identifier: adding an ID
//! spawns its GPUI task, and removing an ID drops the owned [`gpui::Task`] to cancel it automatically.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, SharedString, Task, Window};

use crate::Scope;

pub(crate) struct SubscriptionRecipe<M: 'static> {
    pub(crate) id: SharedString,
    pub(crate) spawn: Rc<dyn Fn(&mut Window, &mut App, Scope<M>) -> Task<()>>,
}

impl<M: 'static> Clone for SubscriptionRecipe<M> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            spawn: self.spawn.clone(),
        }
    }
}

/// Declarative set of active background/timer streams returned by a view's `subscriptions(&state)` fn.
pub struct Subscription<M: 'static> {
    pub(crate) recipes: Vec<SubscriptionRecipe<M>>,
}

impl<M: 'static> Default for Subscription<M> {
    fn default() -> Self {
        Self::none()
    }
}

impl<M: 'static> Subscription<M> {
    /// Empty subscription set (cancels all active subscriptions).
    pub fn none() -> Self {
        Self {
            recipes: Vec::new(),
        }
    }

    /// Combines multiple [`Subscription`] groups into one deduplicated recipe list.
    pub fn batch(subs: impl IntoIterator<Item = Subscription<M>>) -> Self {
        let mut recipes = Vec::new();
        for sub in subs {
            for r in sub.recipes {
                if !recipes.iter().any(|existing: &SubscriptionRecipe<M>| existing.id == r.id) {
                    recipes.push(r);
                }
            }
        }
        Self { recipes }
    }

    /// Fires `tick()` every `period` while a subscription with `id` remains active.
    pub fn interval(
        id: impl Into<SharedString>,
        period: Duration,
        tick: impl Fn() -> M + 'static,
    ) -> Self {
        let period = period.max(Duration::from_millis(16));
        let tick = Rc::new(tick);
        Self {
            recipes: vec![SubscriptionRecipe {
                id: id.into(),
                spawn: Rc::new(move |window, cx, scope| {
                    let bg = cx.background_executor().clone();
                    let tick = tick.clone();
                    window.spawn(cx, async move |cx| loop {
                        bg.timer(period).await;
                        let msg = tick();
                        if cx.update(|win, app| scope.send(msg, win, app)).is_err() {
                            break;
                        }
                    })
                }),
            }],
        }
    }

    /// Polls `poll_fn()` every `period` and dispatches every emitted message sequentially.
    pub fn poll(
        id: impl Into<SharedString>,
        period: Duration,
        poll_fn: impl Fn() -> Vec<M> + 'static,
    ) -> Self {
        let period = period.max(Duration::from_millis(16));
        let poll_fn = Rc::new(poll_fn);
        Self {
            recipes: vec![SubscriptionRecipe {
                id: id.into(),
                spawn: Rc::new(move |window, cx, scope| {
                    let bg = cx.background_executor().clone();
                    let poll_fn = poll_fn.clone();
                    window.spawn(cx, async move |cx| loop {
                        bg.timer(period).await;
                        let msgs = poll_fn();
                        if msgs.is_empty() {
                            continue;
                        }
                        if cx
                            .update(|win, app| {
                                for msg in msgs {
                                    scope.send(msg, win, app);
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    })
                }),
            }],
        }
    }

    /// Subscribes to browser `popstate` / `hashchange` history events on `wasm32` (no-op on native).
    pub fn on_browser_popstate(
        id: impl Into<SharedString>,
        on_hash: impl Fn(String) -> M + 'static,
    ) -> Self {
        let on_hash = Rc::new(on_hash);
        Self {
            recipes: vec![SubscriptionRecipe {
                id: id.into(),
                spawn: Rc::new(move |window, cx, scope| {
                    #[cfg(not(target_family = "wasm"))]
                    {
                        let _ = (window, cx, scope, &on_hash);
                        Task::ready(())
                    }
                    #[cfg(target_family = "wasm")]
                    {
                        spawn_wasm_popstate_task(window, cx, scope, on_hash.clone())
                    }
                }),
            }],
        }
    }

    /// Maps all messages emitted by `self` into a parent message type `N`.
    pub fn map<N: 'static>(self, map: impl Fn(M) -> N + Clone + 'static) -> Subscription<N> {
        let recipes = self
            .recipes
            .into_iter()
            .map(|r| {
                let mapper = map.clone();
                SubscriptionRecipe {
                    id: r.id,
                    spawn: Rc::new(move |win, cx, parent_scope| {
                        let child_scope = parent_scope.map(mapper.clone());
                        (r.spawn)(win, cx, child_scope)
                    }),
                }
            })
            .collect();
        Subscription { recipes }
    }
}

#[cfg(target_family = "wasm")]
fn spawn_wasm_popstate_task<M: 'static>(
    window: &mut Window,
    cx: &mut App,
    scope: Scope<M>,
    on_hash: Rc<dyn Fn(String) -> M + 'static>,
) -> Task<()> {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};

    let (tx, mut rx) = futures::channel::mpsc::unbounded::<String>();
    let Some(web_win) = web_sys::window() else {
        return Task::ready(());
    };
    let handler = Closure::wrap(Box::new(move |_ev: JsValue| {
        let hash = web_sys::window()
            .and_then(|w| w.location().hash().ok())
            .map(|h| h.trim_start_matches('#').to_string())
            .unwrap_or_default();
        let _ = tx.unbounded_send(hash);
    }) as Box<dyn FnMut(JsValue)>);

    let fn_ref: js_sys::Function = handler.as_ref().unchecked_ref::<js_sys::Function>().clone();
    if let Ok(add_fn) = js_sys::Reflect::get(&web_win, &JsValue::from_str("addEventListener"))
        .and_then(|v| v.dyn_into::<js_sys::Function>())
    {
        let _ = add_fn.call2(&web_win, &JsValue::from_str("popstate"), &fn_ref);
        let _ = add_fn.call2(&web_win, &JsValue::from_str("hashchange"), &fn_ref);
    }

    struct PopstateGuard {
        closure: Option<Closure<dyn FnMut(JsValue)>>,
        fn_ref: js_sys::Function,
    }
    impl Drop for PopstateGuard {
        fn drop(&mut self) {
            if let Some(web_win) = web_sys::window()
                && let Ok(rem_fn) =
                    js_sys::Reflect::get(&web_win, &JsValue::from_str("removeEventListener"))
                        .and_then(|v| v.dyn_into::<js_sys::Function>())
            {
                let _ = rem_fn.call2(&web_win, &JsValue::from_str("popstate"), &self.fn_ref);
                let _ = rem_fn.call2(&web_win, &JsValue::from_str("hashchange"), &self.fn_ref);
            }
            drop(self.closure.take());
        }
    }

    let _guard = PopstateGuard {
        closure: Some(handler),
        fn_ref,
    };

    window.spawn(cx, async move |cx| {
        use futures::StreamExt as _;
        let _guard_keep = _guard;
        while let Some(hash) = rx.next().await {
            let msg = on_hash(hash);
            if cx.update(|win, app| scope.send(msg, win, app)).is_err() {
                break;
            }
        }
    })
}
