//! Typed navigation [`Router<R>`] with modal stacking + `wasm32` hash URL synchronization,
//! paired with reactive multi-window [`SharedState<T>`].

use gpui::{App, AppContext, Context, Entity};

use crate::{NavStackState, NavTransition};

/// URL / deep-link codec for typed routes.
pub trait RouteCodec: Clone + PartialEq + 'static {
    fn to_path(&self) -> String;
    fn from_path(path: &str) -> Option<Self>;
}

/// Declarative navigation state tracking main route history, active modal overlay route,
/// and transition direction across native windows and `wasm32` URLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Router<R: Clone + PartialEq> {
    stack: NavStackState<R>,
    modal: Option<R>,
}

impl<R: Clone + PartialEq> Router<R> {
    pub fn new(root: R) -> Self {
        Self {
            stack: NavStackState::new(root),
            modal: None,
        }
    }

    /// Initializes the router from the browser URL `#/path` hash on `wasm32`, or falls back to `default`.
    pub fn from_browser_or(default: R) -> Self
    where
        R: RouteCodec,
    {
        #[cfg(target_family = "wasm")]
        {
            if let Some(hash) = web_sys::window()
                .and_then(|w| w.location().hash().ok())
                .map(|h| h.trim_start_matches('#').to_string())
                && !hash.is_empty()
                && let Some(parsed) = R::from_path(&hash)
            {
                return Self::new(parsed);
            }
        }
        Self::new(default)
    }

    pub fn current(&self) -> &R {
        self.stack.current()
    }

    pub fn modal(&self) -> Option<&R> {
        self.modal.as_ref()
    }

    pub fn can_go_back(&self) -> bool {
        self.modal.is_some() || self.stack.can_pop()
    }

    pub fn can_go_forward(&self) -> bool {
        self.stack.can_forward()
    }

    pub fn depth(&self) -> usize {
        self.stack.depth()
    }

    pub fn last_transition(&self) -> NavTransition {
        self.stack.last_transition()
    }

    /// Navigates to `route` (clearing any open modal) and returns `true` if history changed.
    pub fn navigate(&mut self, route: R) -> bool {
        self.modal = None;
        self.stack.push(route)
    }

    pub fn replace(&mut self, route: R) {
        self.modal = None;
        self.stack.replace(route);
    }

    /// Dismisses an active modal route first, or pops the main route stack.
    pub fn back(&mut self) -> bool {
        if self.modal.take().is_some() {
            return true;
        }
        self.stack.pop().is_some()
    }

    pub fn forward(&mut self) -> bool {
        self.stack.forward().is_some()
    }

    pub fn pop_to_root(&mut self) -> usize {
        self.modal = None;
        self.stack.pop_to_root()
    }

    pub fn open_modal(&mut self, route: R) {
        self.modal = Some(route);
    }

    pub fn close_modal(&mut self) -> bool {
        self.modal.take().is_some()
    }

    /// Reconciles router state from a browser URL `#/path` hash (`popstate` / `hashchange`), returning `true` if navigated.
    pub fn sync_from_hash(&mut self, raw_hash: &str) -> bool
    where
        R: RouteCodec,
    {
        let clean = raw_hash.trim_start_matches('#').trim();
        let Some(target) = R::from_path(clean) else {
            return false;
        };
        if *self.current() == target && self.modal.is_none() {
            return false;
        }
        self.navigate(target)
    }

    /// Synchronizes `window.location.hash` on `wasm32` (no-op on native desktop/headless).
    pub fn sync_browser_hash(&self)
    where
        R: RouteCodec,
    {
        #[cfg(target_family = "wasm")]
        {
            if let Some(loc) = web_sys::window().map(|w| w.location()) {
                let target = self.current().to_path();
                let formatted = if target.starts_with('#') {
                    target
                } else {
                    format!("#{target}")
                };
                let _ = loc.set_hash(&formatted);
            }
        }
    }
}

/// Shared reactive state container synchronizing changes across primary and secondary GPUI windows.
#[derive(Clone)]
pub struct SharedState<T: 'static> {
    entity: Entity<T>,
}

impl<T: 'static> SharedState<T> {
    pub fn new(initial: T, cx: &mut App) -> Self {
        Self {
            entity: cx.new(|_| initial),
        }
    }

    pub fn entity(&self) -> &Entity<T> {
        &self.entity
    }

    pub fn read<'a>(&self, cx: &'a App) -> &'a T {
        self.entity.read(cx)
    }

    /// Mutates the shared state and notifies every subscribed window/view automatically.
    pub fn update<R>(&self, cx: &mut App, f: impl FnOnce(&mut T, &mut Context<T>) -> R) -> R {
        self.entity.update(cx, |this, cx| {
            let out = f(this, cx);
            cx.notify();
            out
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum AppRoute {
        Home,
        Room(String),
        SettingsModal,
    }

    impl RouteCodec for AppRoute {
        fn to_path(&self) -> String {
            match self {
                Self::Home => "/".into(),
                Self::Room(id) => format!("/room/{id}"),
                Self::SettingsModal => "/settings".into(),
            }
        }

        fn from_path(path: &str) -> Option<Self> {
            let clean = path.trim();
            if clean == "/" {
                Some(Self::Home)
            } else if let Some(id) = clean.strip_prefix("/room/") {
                Some(Self::Room(id.to_string()))
            } else if clean == "/settings" {
                Some(Self::SettingsModal)
            } else {
                None
            }
        }
    }

    #[test]
    fn router_handles_modals_first_on_back_and_codec_roundtrips() {
        let mut router = Router::new(AppRoute::Home);
        assert!(router.navigate(AppRoute::Room("abc".into())));
        assert_eq!(router.depth(), 2);

        router.open_modal(AppRoute::SettingsModal);
        assert_eq!(router.modal(), Some(&AppRoute::SettingsModal));
        assert!(router.back());
        assert_eq!(router.modal(), None);
        assert_eq!(router.current(), &AppRoute::Room("abc".into()));

        assert!(router.back());
        assert_eq!(router.current(), &AppRoute::Home);
        assert!(router.forward());
        assert_eq!(router.current(), &AppRoute::Room("abc".into()));

        let encoded = router.current().to_path();
        assert_eq!(AppRoute::from_path(&encoded), Some(AppRoute::Room("abc".into())));
    }
}
