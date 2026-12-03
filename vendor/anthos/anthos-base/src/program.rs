//! Elm-style `State` + `Msg` + `Command` + `Scope` + `ComponentView` application runtime
//! eliminating manual `window.use_keyed_state`, closure entity cloning, and `cx.notify()` sprawl.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{
    px, AnyElement, App, AppContext, Bounds, ClickEvent, Context, ElementId, Entity, IntoElement,
    PathPromptOptions, Pixels, Render, SharedString, Size, Task, TitlebarOptions, Window,
    WindowBounds, WindowHandle, WindowOptions,
};

use crate::root::{open_root_window, Root};
use crate::subscription::Subscription;

/// Declarative window configuration for launching an Anthos application or sub-window.
#[derive(Clone, Debug)]
pub struct AppConfig {
    pub title: SharedString,
    pub initial_size: Size<Pixels>,
    pub min_size: Size<Pixels>,
    pub centered: bool,
    pub custom_titlebar: bool,
}

impl AppConfig {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            initial_size: Size::new(px(1280.0), px(820.0)),
            min_size: Size::new(px(320.0), px(420.0)),
            centered: true,
            custom_titlebar: false,
        }
    }

    pub fn size(mut self, width: Pixels, height: Pixels) -> Self {
        self.initial_size = Size::new(width, height);
        self
    }

    pub fn min_size(mut self, width: Pixels, height: Pixels) -> Self {
        self.min_size = Size::new(width, height);
        self
    }

    pub fn centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    /// Hides the OS window frame titlebar so custom [`TitleBar`] drag/snap regions control it.
    pub fn custom_titlebar(mut self, enabled: bool) -> Self {
        self.custom_titlebar = enabled;
        self
    }

    pub fn into_window_options(self, cx: &mut App) -> WindowOptions {
        let bounds = Bounds::centered(None, self.initial_size, cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(self.min_size),
            titlebar: Some(TitlebarOptions {
                title: Some(self.title),
                appears_transparent: self.custom_titlebar,
                traffic_light_position: self
                    .custom_titlebar
                    .then(|| gpui::point(px(12.0), px(12.0))),
            }),
            ..Default::default()
        }
    }
}

impl From<&'static str> for AppConfig {
    fn from(title: &'static str) -> Self {
        Self::new(title)
    }
}

impl From<String> for AppConfig {
    fn from(title: String) -> Self {
        Self::new(title)
    }
}

impl From<SharedString> for AppConfig {
    fn from(title: SharedString) -> Self {
        Self::new(title)
    }
}

/// Native or browser file/directory picker configuration passed to [`Command::pick_files`].
#[derive(Clone, Debug, Default)]
pub struct FileDialogOptions {
    pub directories: bool,
    pub multiple: bool,
    pub prompt: Option<SharedString>,
}

impl FileDialogOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn directories(mut self, directories: bool) -> Self {
        self.directories = directories;
        self
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    pub fn prompt(mut self, prompt: impl Into<SharedString>) -> Self {
        self.prompt = Some(prompt.into());
        self
    }
}

/// Side effect returned from `boot` or `update` callbacks cleanly outside `render`.
#[must_use = "Return `Command` from `boot` or `update` (or return `Command::None`)."]
pub enum Command<M: 'static> {
    None,
    Emit(M),
    Perform(Pin<Box<dyn Future<Output = M> + 'static>>),
    PickFiles {
        options: FileDialogOptions,
        map: Box<dyn FnOnce(Vec<PathBuf>) -> M + 'static>,
    },
    SaveFile {
        directory: PathBuf,
        suggested_name: Option<String>,
        map: Box<dyn FnOnce(Option<PathBuf>) -> M + 'static>,
    },
    ReadClipboard {
        map: Box<dyn FnOnce(Option<String>) -> M + 'static>,
    },
    Batch(Vec<Command<M>>),
}

impl<M: 'static> Default for Command<M> {
    fn default() -> Self {
        Self::None
    }
}

impl<M: 'static> Command<M> {
    pub fn none() -> Self {
        Self::None
    }

    pub fn msg(msg: M) -> Self {
        Self::Emit(msg)
    }

    pub fn perform<A: 'static>(
        future: impl Future<Output = A> + 'static,
        map: impl FnOnce(A) -> M + 'static,
    ) -> Self {
        Self::Perform(Box::pin(async move { map(future.await) }))
    }

    /// Opens an OS file/directory picker asynchronously and dispatches `map(selected_paths)`.
    pub fn pick_files(
        options: FileDialogOptions,
        map: impl FnOnce(Vec<PathBuf>) -> M + 'static,
    ) -> Self {
        Self::PickFiles {
            options,
            map: Box::new(map),
        }
    }

    /// Opens an OS save-file dialog asynchronously and dispatches `map(chosen_path)`.
    pub fn save_file(
        directory: impl Into<PathBuf>,
        suggested_name: Option<String>,
        map: impl FnOnce(Option<PathBuf>) -> M + 'static,
    ) -> Self {
        Self::SaveFile {
            directory: directory.into(),
            suggested_name,
            map: Box::new(map),
        }
    }

    /// Reads UTF-8 text from the clipboard (synchronously on native, via `navigator.clipboard.readText()` on `wasm32`).
    pub fn read_clipboard(map: impl FnOnce(Option<String>) -> M + 'static) -> Self {
        Self::ReadClipboard { map: Box::new(map) }
    }

    pub fn batch(cmds: impl IntoIterator<Item = Command<M>>) -> Self {
        let mut flat = Vec::new();
        for cmd in cmds {
            match cmd {
                Self::None => {}
                Self::Batch(inner) => flat.extend(inner),
                other => flat.push(other),
            }
        }
        if flat.is_empty() {
            Self::None
        } else if flat.len() == 1 {
            flat.pop().unwrap_or(Self::None)
        } else {
            Self::Batch(flat)
        }
    }

    pub fn map<N: 'static>(self, f: impl Fn(M) -> N + Clone + 'static) -> Command<N> {
        match self {
            Self::None => Command::None,
            Self::Emit(m) => Command::Emit(f(m)),
            Self::Perform(fut) => {
                let mapper = f;
                Command::Perform(Box::pin(async move { mapper(fut.await) }))
            }
            Self::PickFiles { options, map } => {
                let mapper = f;
                Command::PickFiles {
                    options,
                    map: Box::new(move |paths| mapper(map(paths))),
                }
            }
            Self::SaveFile {
                directory,
                suggested_name,
                map,
            } => {
                let mapper = f;
                Command::SaveFile {
                    directory,
                    suggested_name,
                    map: Box::new(move |path| mapper(map(path))),
                }
            }
            Self::ReadClipboard { map } => {
                let mapper = f;
                Command::ReadClipboard {
                    map: Box::new(move |text| mapper(map(text))),
                }
            }
            Self::Batch(list) => Command::Batch(
                list.into_iter()
                    .map(|c| c.map(f.clone()))
                    .collect(),
            ),
        }
    }
}

/// Cloneable message dispatcher passed into `view(&state, &ui, window, cx)`.
///
/// Replaces manual `Entity<T>` cloning and explicit `cx.notify()` calls in event handlers.
pub struct Scope<M: 'static> {
    dispatch: Rc<dyn Fn(M, &mut Window, &mut App) + 'static>,
}

impl<M: 'static> Clone for Scope<M> {
    fn clone(&self) -> Self {
        Self { dispatch: self.dispatch.clone() }
    }
}

impl<M: 'static> Scope<M> {
    pub fn new(dispatch: impl Fn(M, &mut Window, &mut App) + 'static) -> Self {
        Self { dispatch: Rc::new(dispatch) }
    }

    /// Dispatch a message immediately inside an event callback.
    pub fn send(&self, msg: M, window: &mut Window, cx: &mut App) {
        (self.dispatch)(msg, window, cx);
    }

    /// Build a zero-arg event callback `Fn(&mut Window, &mut App)` that emits `msg`.
    pub fn emit(&self, msg: M) -> impl Fn(&mut Window, &mut App) + Clone + 'static
    where
        M: Clone,
    {
        let dispatch = self.dispatch.clone();
        move |window, cx| dispatch(msg.clone(), window, cx)
    }

    /// Build a click handler `Fn(&ClickEvent, &mut Window, &mut App)` that emits `msg`.
    pub fn click(&self, msg: M) -> impl Fn(&ClickEvent, &mut Window, &mut App) + Clone + 'static
    where
        M: Clone,
    {
        let dispatch = self.dispatch.clone();
        move |_, window, cx| dispatch(msg.clone(), window, cx)
    }

    /// Map a widget's value change `Fn(T, &mut Window, &mut App)` directly into `M`.
    pub fn bind<T: 'static>(
        &self,
        map: impl Fn(T) -> M + Clone + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + Clone + 'static {
        let dispatch = self.dispatch.clone();
        move |val, window, cx| dispatch(map(val), window, cx)
    }

    /// Project a child `Scope<C>` whose messages are mapped up into `M`.
    pub fn map<C: 'static>(&self, map: impl Fn(C) -> M + Clone + 'static) -> Scope<C> {
        let dispatch = self.dispatch.clone();
        Scope::new(move |child_msg, window, cx| dispatch(map(child_msg), window, cx))
    }
}

type UpdateFn<S, M> = Rc<dyn Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static>;
type ViewFn<S, M> = Rc<dyn Fn(&S, &Scope<M>, &mut Window, &mut App) -> AnyElement + 'static>;
type SubscriptionFn<S, M> = Rc<dyn Fn(&S) -> Subscription<M> + 'static>;

/// Stateful GPUI `Render` view hosting a pure `State` + `Msg` + `update` + `view` loop,
/// with optional declarative [`Subscription<M>`] task lifecycle management.
///
/// Can be mounted directly inside existing GPUI views (`div().child(component_view)`) or
/// launched as a standalone window via [`open_program_window`] / `anthos_kit::run`.
pub struct ComponentView<S: 'static, M: 'static> {
    state: S,
    update: UpdateFn<S, M>,
    view: ViewFn<S, M>,
    subscriptions: Option<SubscriptionFn<S, M>>,
    active_subs: HashMap<SharedString, Task<()>>,
}

impl<S: 'static, M: 'static> ComponentView<S, M> {
    /// Create a live [`Entity<ComponentView<S, M>>`] inside a `Window`.
    pub fn new<V: IntoElement>(
        boot: impl FnOnce(&mut Window, &mut App) -> (S, Command<M>),
        update: impl Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static,
        view: impl Fn(&S, &Scope<M>, &mut Window, &mut App) -> V + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::create_inner(boot, update, None, view, window, cx)
    }

    /// Create a live [`Entity<ComponentView<S, M>>`] with declarative [`Subscription<M>`] reconciliation.
    pub fn with_subscriptions<V: IntoElement>(
        boot: impl FnOnce(&mut Window, &mut App) -> (S, Command<M>),
        update: impl Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static,
        subscriptions: impl Fn(&S) -> Subscription<M> + 'static,
        view: impl Fn(&S, &Scope<M>, &mut Window, &mut App) -> V + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::create_inner(boot, update, Some(Rc::new(subscriptions)), view, window, cx)
    }

    /// Mount an `R1`-isolated stateful sub-program anchored to `id` inside a render tree.
    pub fn sub_view<V: IntoElement>(
        id: impl Into<ElementId>,
        boot: impl FnOnce(&mut Window, &mut App) -> (S, Command<M>),
        update: impl Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static,
        view: impl Fn(&S, &Scope<M>, &mut Window, &mut App) -> V + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::keyed(id, boot, update, view, window, cx)
    }

    fn create_inner<V: IntoElement>(
        boot: impl FnOnce(&mut Window, &mut App) -> (S, Command<M>),
        update: impl Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static,
        subscriptions: Option<SubscriptionFn<S, M>>,
        view: impl Fn(&S, &Scope<M>, &mut Window, &mut App) -> V + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let (initial, boot_cmd) = boot(window, cx);
        let update_rc: UpdateFn<S, M> = Rc::new(update);
        let view_rc: ViewFn<S, M> =
            Rc::new(move |s, scope, w, app| view(s, scope, w, app).into_any_element());
        let entity = cx.new(|_| Self {
            state: initial,
            update: update_rc,
            view: view_rc,
            subscriptions,
            active_subs: HashMap::new(),
        });
        Self::reconcile_subscriptions(&entity, window, cx);
        Self::run_command(&entity, boot_cmd, window, cx);
        entity
    }

    /// Acquire or initialize a [`ComponentView`] anchored to `id` inside a render tree.
    pub fn keyed<V: IntoElement>(
        id: impl Into<ElementId>,
        boot: impl FnOnce(&mut Window, &mut App) -> (S, Command<M>),
        update: impl Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static,
        view: impl Fn(&S, &Scope<M>, &mut Window, &mut App) -> V + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let holder = window.use_keyed_state((id.into(), "anthos_component_view"), cx, |win, cx| {
            Self::new(boot, update, view, win, cx)
        });
        holder.read(cx).clone()
    }

    pub fn state(&self) -> &S {
        &self.state
    }

    pub fn dispatch_on(entity: &Entity<Self>, msg: M, window: &mut Window, cx: &mut App) {
        let cmd = entity.update(cx, |this, cx| {
            let updater = this.update.clone();
            let cmd = updater(&mut this.state, msg, window, cx);
            cx.notify();
            cmd
        });
        Self::reconcile_subscriptions(entity, window, cx);
        Self::run_command(entity, cmd, window, cx);
    }

    fn reconcile_subscriptions(entity: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let ent = entity.clone();
        let scope = Scope::new(move |msg, win, app| {
            Self::dispatch_on(&ent, msg, win, app);
        });

        let recipes = entity.update(cx, |this, _| {
            let Some(ref sub_fn) = this.subscriptions else {
                this.active_subs.clear();
                return Vec::new();
            };
            let desired = sub_fn(&this.state);
            this.active_subs
                .retain(|id, _| desired.recipes.iter().any(|r| &r.id == id));
            desired
                .recipes
                .into_iter()
                .filter(|r| !this.active_subs.contains_key(&r.id))
                .collect::<Vec<_>>()
        });

        if recipes.is_empty() {
            return;
        }

        let spawned: Vec<(SharedString, Task<()>)> = recipes
            .into_iter()
            .map(|r| {
                let task = (r.spawn)(window, cx, scope.clone());
                (r.id, task)
            })
            .collect();

        entity.update(cx, |this, _| {
            for (id, task) in spawned {
                this.active_subs.insert(id, task);
            }
        });
    }

    fn run_command(entity: &Entity<Self>, cmd: Command<M>, window: &mut Window, cx: &mut App) {
        match cmd {
            Command::None => {}
            Command::Emit(msg) => {
                let ent = entity.clone();
                window.defer(cx, move |win, app| {
                    Self::dispatch_on(&ent, msg, win, app);
                });
            }
            Command::Perform(fut) => {
                let weak = entity.downgrade();
                window
                    .spawn(cx, async move |cx| {
                        let msg = fut.await;
                        let _ = cx.update(|win, app| {
                            if let Some(ent) = weak.upgrade() {
                                Self::dispatch_on(&ent, msg, win, app);
                            }
                        });
                    })
                    .detach();
            }
            Command::PickFiles { options, map } => {
                let prompt_opts = PathPromptOptions {
                    files: true,
                    directories: options.directories,
                    multiple: options.multiple,
                    prompt: options.prompt,
                };
                let rx = cx.prompt_for_paths(prompt_opts);
                let weak = entity.downgrade();
                window
                    .spawn(cx, async move |cx| {
                        let picked = rx.await.ok().and_then(|r| r.ok()).flatten().unwrap_or_default();
                        let msg = map(picked);
                        let _ = cx.update(|win, app| {
                            if let Some(ent) = weak.upgrade() {
                                Self::dispatch_on(&ent, msg, win, app);
                            }
                        });
                    })
                    .detach();
            }
            Command::SaveFile {
                directory,
                suggested_name,
                map,
            } => {
                let rx = cx.prompt_for_new_path(&directory, suggested_name.as_deref());
                let weak = entity.downgrade();
                window
                    .spawn(cx, async move |cx| {
                        let picked = rx.await.ok().and_then(|r| r.ok()).flatten();
                        let msg = map(picked);
                        let _ = cx.update(|win, app| {
                            if let Some(ent) = weak.upgrade() {
                                Self::dispatch_on(&ent, msg, win, app);
                            }
                        });
                    })
                    .detach();
            }
            Command::ReadClipboard { map } => {
                #[cfg(not(target_family = "wasm"))]
                {
                    let msg = map(crate::clipboard::read_clipboard_text(cx));
                    let ent = entity.clone();
                    window.defer(cx, move |win, app| {
                        Self::dispatch_on(&ent, msg, win, app);
                    });
                }
                #[cfg(target_family = "wasm")]
                {
                    let sync_fallback = crate::clipboard::read_clipboard_text(cx);
                    let rx = read_wasm_clipboard_async();
                    let weak = entity.downgrade();
                    window
                        .spawn(cx, async move |cx| {
                            let val = match rx {
                                Some(rx) => rx.await.ok().flatten().or(sync_fallback),
                                None => sync_fallback,
                            };
                            let msg = map(val);
                            let _ = cx.update(|win, app| {
                                if let Some(ent) = weak.upgrade() {
                                    Self::dispatch_on(&ent, msg, win, app);
                                }
                            });
                        })
                        .detach();
                }
            }
            Command::Batch(cmds) => {
                for c in cmds {
                    Self::run_command(entity, c, window, cx);
                }
            }
        }
    }
}

impl<S: 'static, M: 'static> Render for ComponentView<S, M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ent = cx.entity();
        let scope = Scope::new(move |msg, win, app| {
            Self::dispatch_on(&ent, msg, win, app);
        });
        (self.view)(&self.state, &scope, window, cx)
    }
}

/// Opens a root window hosting a [`ComponentView<S, M>`] inside [`Root`].
pub fn open_program_window<S, M, V>(
    config: impl Into<AppConfig>,
    cx: &mut App,
    boot: impl FnOnce(&mut Window, &mut App) -> (S, Command<M>),
    update: impl Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static,
    view: impl Fn(&S, &Scope<M>, &mut Window, &mut App) -> V + 'static,
) -> gpui::Result<WindowHandle<Root>>
where
    S: 'static,
    M: 'static,
    V: IntoElement,
{
    let opts = config.into().into_window_options(cx);
    open_root_window(opts, cx, |window, cx| {
        let child = ComponentView::new(boot, update, view, window, cx);
        ProgramHostWrapper { child }
    })
}

/// Opens a root window hosting a subscription-managed [`ComponentView<S, M>`] inside [`Root`].
pub fn open_program_window_with_subscriptions<S, M, V>(
    config: impl Into<AppConfig>,
    cx: &mut App,
    boot: impl FnOnce(&mut Window, &mut App) -> (S, Command<M>),
    update: impl Fn(&mut S, M, &mut Window, &mut App) -> Command<M> + 'static,
    subscriptions: impl Fn(&S) -> Subscription<M> + 'static,
    view: impl Fn(&S, &Scope<M>, &mut Window, &mut App) -> V + 'static,
) -> gpui::Result<WindowHandle<Root>>
where
    S: 'static,
    M: 'static,
    V: IntoElement,
{
    let opts = config.into().into_window_options(cx);
    open_root_window(opts, cx, |window, cx| {
        let child = ComponentView::with_subscriptions(boot, update, subscriptions, view, window, cx);
        ProgramHostWrapper { child }
    })
}

struct ProgramHostWrapper<S: 'static, M: 'static> {
    child: Entity<ComponentView<S, M>>,
}

impl<S: 'static, M: 'static> Render for ProgramHostWrapper<S, M> {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.child.clone()
    }
}

#[cfg(target_family = "wasm")]
fn read_wasm_clipboard_async() -> Option<futures::channel::oneshot::Receiver<Option<String>>> {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};

    let win = web_sys::window()?;
    let nav = js_sys::Reflect::get(&win, &JsValue::from_str("navigator")).ok()?;
    let clip = js_sys::Reflect::get(&nav, &JsValue::from_str("clipboard")).ok()?;
    let read_fn: js_sys::Function = js_sys::Reflect::get(&clip, &JsValue::from_str("readText"))
        .ok()?
        .dyn_into()
        .ok()?;
    let promise: js_sys::Promise = read_fn.call0(&clip).ok()?.dyn_into().ok()?;
    let (tx, rx) = futures::channel::oneshot::channel::<Option<String>>();
    let tx_ok = std::rc::Rc::new(std::cell::RefCell::new(Some(tx)));
    let tx_err = tx_ok.clone();
    let on_ok = Closure::once(Box::new(move |val: JsValue| {
        if let Some(sender) = tx_ok.borrow_mut().take() {
            let _ = sender.send(val.as_string());
        }
    }) as Box<dyn FnOnce(JsValue)>);
    let on_err = Closure::once(Box::new(move |_err: JsValue| {
        if let Some(sender) = tx_err.borrow_mut().take() {
            let _ = sender.send(None);
        }
    }) as Box<dyn FnOnce(JsValue)>);
    let _ = promise.then2(&on_ok, &on_err);
    on_ok.forget();
    on_err.forget();
    Some(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_config_defaults_and_command_combinators_work() {
        let cfg = AppConfig::from("Demo")
            .size(px(1024.0), px(720.0))
            .min_size(px(360.0), px(480.0));
        assert_eq!(cfg.title.as_ref(), "Demo");
        assert_eq!(cfg.initial_size.width, px(1024.0));
        assert_eq!(cfg.min_size.width, px(360.0));

        let empty: Command<i32> = Command::batch([Command::None, Command::None]);
        assert!(matches!(empty, Command::None));

        let single: Command<i32> = Command::batch([Command::None, Command::msg(7)]).map(|n| n * 2);
        assert!(matches!(single, Command::Emit(14)));
    }
}
