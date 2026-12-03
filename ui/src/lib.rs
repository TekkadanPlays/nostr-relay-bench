pub mod dossier;
pub mod modals;
pub mod model;
pub mod scoreboard;

use std::collections::HashMap;

use anthos_kit::prelude_strict::*;
use anthos_kit::{HoverCard, StatusBar, StatusBarItem};

use dossier::render_dossier_sheet;
use modals::render_methodology_modal;
use model::{
    compute_run_scores, parse_hash, sort_relays, AreaId, ChangesFile, ComputedRelay, MetaFile,
    ResultsFile, SortCol, WeightClass, WorkloadBaseline,
};
use scoreboard::render_scoreboard_page;

pub struct AppState {
    pub results: ResultsFile,
    pub changes: ChangesFile,
    pub meta: MetaFile,
    pub active_class: WeightClass,
    pub sort_col: SortCol,
    pub sort_desc: bool,
    pub search: String,
    pub area_filter: Option<AreaId>,
    pub selected_relay: Option<String>,
    pub dossier_open: bool,
    pub rival_relay: Option<String>,
    pub method_open: bool,
    pub computed: Vec<ComputedRelay>,
    pub baselines: HashMap<&'static str, WorkloadBaseline>,
    pub main_scroll: Entity<SmoothScrollState>,
}

impl AppState {
    pub fn recompute(&mut self) {
        if let Some(run) = self.results.runs.last() {
            let (rows, base) = compute_run_scores(run, &self.meta, self.active_class);
            self.computed = rows;
            self.baselines = base;
        }
    }

    pub fn sync_browser_state(&self) {
        #[cfg(target_family = "wasm")]
        {
            if let Some(win) = web_sys::window() {
                let info = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&info, &"ready".into(), &wasm_bindgen::JsValue::TRUE);
                let _ = js_sys::Reflect::set(
                    &info,
                    &"relayCount".into(),
                    &wasm_bindgen::JsValue::from_f64(self.computed.len() as f64),
                );
                let _ = js_sys::Reflect::set(
                    &info,
                    &"activeClass".into(),
                    &self.active_class.label().into(),
                );
                let _ = js_sys::Reflect::set(
                    &info,
                    &"dossierOpen".into(),
                    &wasm_bindgen::JsValue::from_bool(self.dossier_open),
                );
                let _ = js_sys::Reflect::set(
                    &info,
                    &"selectedRelay".into(),
                    &self
                        .selected_relay
                        .as_deref()
                        .map(wasm_bindgen::JsValue::from_str)
                        .unwrap_or(wasm_bindgen::JsValue::NULL),
                );
                let _ = js_sys::Reflect::set(&win, &"__BENCH_UI__".into(), &info);
            }
        }
    }

    pub fn push_hash(&self) {
        #[cfg(target_family = "wasm")]
        {
            if let Some(win) = web_sys::window() {
                let hash = if self.method_open {
                    "#method".to_owned()
                } else if self.dossier_open
                    && let Some(ref id) = self.selected_relay
                {
                    format!("#{id}")
                } else {
                    "#overview".to_owned()
                };
                let _ = win.location().set_hash(&hash);
            }
        }
    }
}

#[derive(Clone)]
pub enum Msg {
    SelectClass(usize),
    PickSort(usize),
    SearchChanged(String),
    ClearSearch,
    OpenDossier(String),
    SetDossierOpen(bool),
    SelectRival(Option<String>),
    SelectAreaFilter(usize),
    SetMethodOpen(bool),
    ToggleAppearance,
}

pub fn boot_with_json(
    results_json: &str,
    changes_json: &str,
    meta_json: &str,
    initial_hash: &str,
    _window: &mut Window,
    cx: &mut App,
) -> (AppState, Command<Msg>) {
    Theme::apply_mood(DomainMood::Workstation, cx);

    let results: ResultsFile = serde_json::from_str(results_json).unwrap_or_default();
    let changes: ChangesFile = serde_json::from_str(changes_json).unwrap_or_default();
    let meta: MetaFile = serde_json::from_str(meta_json).unwrap_or_default();
    let (method_open, hash_relay) = parse_hash(initial_hash);

    let active_class = WeightClass::CrashSafe;
    let mut state = AppState {
        results,
        changes,
        meta,
        active_class,
        sort_col: SortCol::Capability,
        sort_desc: true,
        search: String::new(),
        area_filter: None,
        selected_relay: hash_relay.clone(),
        dossier_open: hash_relay.is_some(),
        rival_relay: None,
        method_open,
        computed: Vec::new(),
        baselines: HashMap::new(),
        main_scroll: cx.new(|_| SmoothScrollState::new()),
    };
    state.recompute();

    if let Some(ref rid) = hash_relay
        && let Some(r) = state.computed.iter().find(|r| &r.id == rid)
        && !r.qualifies(active_class)
    {
        state.active_class = WeightClass::OpenWire;
        state.recompute();
    }

    if state.selected_relay.is_none() {
        let mut sorted: Vec<&ComputedRelay> = state
            .computed
            .iter()
            .filter(|r| r.qualifies(state.active_class))
            .collect();
        sort_relays(&mut sorted, SortCol::Capability, true);
        state.selected_relay = sorted.first().map(|r| r.id.clone());
    }

    state.sync_browser_state();
    (state, Command::None)
}

pub fn update(
    state: &mut AppState,
    msg: Msg,
    window: &mut Window,
    cx: &mut App,
) -> Command<Msg> {
    match msg {
        Msg::SelectClass(idx) => {
            let wc = WeightClass::from_index(idx);
            if state.active_class != wc {
                state.active_class = wc;
                state.recompute();
            }
        }
        Msg::PickSort(idx) => {
            if let Some(&col) = SortCol::ALL.get(idx) {
                if state.sort_col == col {
                    state.sort_desc = !state.sort_desc;
                } else {
                    state.sort_col = col;
                    state.sort_desc = col.default_desc();
                }
            }
        }
        Msg::SearchChanged(q) => {
            state.search = q;
        }
        Msg::ClearSearch => {
            state.search.clear();
        }
        Msg::OpenDossier(id) => {
            if state.rival_relay.as_deref() == Some(id.as_str()) {
                state.rival_relay = None;
            }
            state.selected_relay = Some(id);
            state.dossier_open = true;
            state.method_open = false;
            state.push_hash();
        }
        Msg::SetDossierOpen(open) => {
            state.dossier_open = open;
            state.push_hash();
        }
        Msg::SelectRival(riv) => {
            state.rival_relay = riv;
        }
        Msg::SelectAreaFilter(idx) => {
            state.area_filter = if idx == 0 {
                None
            } else {
                AreaId::ALL.get(idx - 1).copied()
            };
        }
        Msg::SetMethodOpen(open) => {
            state.method_open = open;
            if open {
                state.dossier_open = false;
            }
            state.push_hash();
        }
        Msg::ToggleAppearance => {
            let is_dark = cx.app_settings().resolved_appearance(Some(window.appearance()))
                == Appearance::Dark;
            let next = if is_dark {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            GlobalAppSettings::update(Some(window), cx, |g| g.theme_mode = next);
        }
    }

    state.sync_browser_state();
    Command::None
}

pub fn view(
    state: &AppState,
    scope: &Scope<Msg>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let vp = resolve_viewport(window, cx).class;
    let compact = vp.is_compact();
    let theme = cx.theme().clone();
    let run_ref = state.results.runs.last();
    let date_txt = run_ref.map(|r| r.date.as_str()).unwrap_or("—");

    let gate_counts = [
        state.computed.iter().filter(|r| r.qualifies_open).count(),
        state.computed.iter().filter(|r| r.qualifies_spec).count(),
        state.computed.iter().filter(|r| r.qualifies_crash_safe).count(),
        state.computed.iter().filter(|r| r.qualifies_homeserver).count(),
    ];
    let gate_order = [
        WeightClass::CrashSafe,
        WeightClass::FullStackHomeserver,
        WeightClass::SpecCompliant,
        WeightClass::OpenWire,
    ];

    let make_gate_bar = || {
        let mut bar = HStack::new().align(StackAlign::Center).gap(Space::Xxs);
        for wc in gate_order {
            let active = state.active_class == wc;
            let idx = wc.index();
            let cnt = gate_counts.get(idx).copied().unwrap_or(0);
            let label = if compact {
                match wc {
                    WeightClass::CrashSafe => format!("Crash ({cnt})"),
                    WeightClass::FullStackHomeserver => format!("Full ({cnt})"),
                    WeightClass::SpecCompliant => format!("Spec ({cnt})"),
                    WeightClass::OpenWire => format!("All ({cnt})"),
                }
            } else {
                match wc {
                    WeightClass::CrashSafe => format!("Crash-Safe ({cnt})"),
                    WeightClass::FullStackHomeserver => format!("Full-Stack ({cnt})"),
                    WeightClass::SpecCompliant => format!("Spec >=90% ({cnt})"),
                    WeightClass::OpenWire => format!("Open Wire ({cnt})"),
                }
            };
            let btn = Button::new(SharedString::from(format!("hdr-wc-{idx}")), label)
                .size(ButtonSize::Xs)
                .variant(if active {
                    ButtonVariant::Default
                } else {
                    ButtonVariant::Outline
                })
                .when(active && !compact, |b| b.icon(Lucide::Check))
                .on_click(scope.bind_arg(Msg::SelectClass, idx));

            if compact {
                bar = bar.child(gpui::div().flex_shrink_0().child(btn));
            } else {
                bar = bar.child(
                    gpui::div().flex_shrink_0().child(
                        HoverCard::new(SharedString::from(format!("hdr-wc-hc-{idx}")))
                            .width(px(300.0))
                            .trigger(btn)
                            .content(
                                VStack::new()
                                    .gap(Space::Xs)
                                    .child(Text::label(format!("{} ({cnt} relays)", wc.label())))
                                    .child(Text::caption(wc.gate_description()).muted()),
                            ),
                    ),
                );
            }
        }
        bar
    };

    let mut header = HeaderBar::new("bench-hdr")
        .leading(Icon::new(Lucide::Zap).size(px(15.0)).color(theme.primary))
        .leading(
            Heading::h4(if compact { "Nostr Bench" } else { "Nostr Relay Bench" }).truncate(),
        )
        .when(!compact, |h| {
            h.leading(Badge::mono(format!("{date_txt} · {} relays", state.computed.len())).size(ControlSize::Xs))
        });

    if compact {
        header = header.sub_bar(make_gate_bar());
    } else {
        header = header.center(make_gate_bar());
    }

    header = header
        .trailing(
            Button::new("hdr-method-btn", if compact { "Method" } else { "Methodology" })
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
                .icon(Lucide::BookOpen)
                .on_click(scope.click(Msg::SetMethodOpen(true))),
        )
        .trailing(
            IconButton::new(
                "hdr-theme-btn",
                if theme.is_dark {
                    Lucide::Sun
                } else {
                    Lucide::Moon
                },
                "Toggle light/dark theme",
            )
            .with_control_size(ControlSize::Xs)
            .variant(ButtonVariant::Ghost)
            .on_click(scope.click(Msg::ToggleAppearance)),
        );

    let main_body = render_scoreboard_page(
        &state.computed,
        state.active_class,
        state.sort_col,
        state.sort_desc,
        &state.search,
        state.selected_relay.as_deref(),
        &state.main_scroll,
        scope.bind(Msg::PickSort),
        scope.bind(Msg::SearchChanged),
        scope.emit(Msg::ClearSearch),
        scope.bind(Msg::OpenDossier),
        window,
        cx,
    );

    let primary = state
        .selected_relay
        .as_deref()
        .and_then(|id| state.computed.iter().find(|r| r.id == id));
    let rival = state
        .rival_relay
        .as_deref()
        .and_then(|id| state.computed.iter().find(|r| r.id == id));

    let dossier_sheet = render_dossier_sheet(
        state.dossier_open,
        run_ref,
        &state.computed,
        &state.baselines,
        primary,
        rival,
        state.area_filter,
        scope.bind(Msg::SetDossierOpen),
        scope.bind(Msg::SelectRival),
        scope.bind(Msg::SelectAreaFilter),
        scope.bind(Msg::OpenDossier),
        window,
        cx,
    );

    let method_modal = render_methodology_modal(
        state.method_open,
        run_ref,
        &state.changes,
        compact,
        scope.bind(Msg::SetMethodOpen),
        scope.bind(Msg::OpenDossier),
    );

    let load_cpus = run_ref
        .and_then(|r| r.settings.get("load_cpus"))
        .and_then(|v| v.as_str())
        .unwrap_or("isolated");
    let relay_cpus = run_ref
        .and_then(|r| r.settings.get("relay_cpus"))
        .and_then(|v| v.as_str())
        .unwrap_or("isolated");

    let status_bar = (!compact).then(|| {
        StatusBar::new("bench-status-bar")
            .left(
                StatusBarItem::new(format!(
                    "{date_txt} · Load {load_cpus} / Relay {relay_cpus} · 80% public / 20% NIP-17 · 10k->50k->200k"
                ))
                .icon(Lucide::Database),
            )
            .right(
                StatusBarItem::new("Methodology & Run Changelog")
                    .icon(Lucide::BookOpen)
                    .on_click(scope.click(Msg::SetMethodOpen(true))),
            )
    });

    let mut shell = AppShell::new("nostr-bench-shell")
        .top_bar(header)
        .center(main_body)
        .center(dossier_sheet)
        .center(method_modal);
    if let Some(sb) = status_bar {
        shell = shell.bottom_bar(sb);
    }
    shell.into_any_element()
}

trait ClickExt<M> {
    fn bind_arg<A: Clone + 'static>(
        &self,
        f: fn(A) -> M,
        arg: A,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static;
}

impl<M: 'static> ClickExt<M> for Scope<M> {
    fn bind_arg<A: Clone + 'static>(
        &self,
        f: fn(A) -> M,
        arg: A,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let sender = self.bind(f);
        move |_, w, cx| sender(arg.clone(), w, cx)
    }
}

#[cfg(target_family = "wasm")]
mod wasm_entry {
    use super::*;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn boot_bench_ui(
        results_json: String,
        changes_json: String,
        meta_json: String,
        initial_hash: String,
    ) -> Result<(), JsValue> {
        let options = anthos_kit::raw::WindowOptions::default();
        anthos_kit::run_web(
            Vec::new(),
            options,
            move |win, cx| {
                boot_with_json(&results_json, &changes_json, &meta_json, &initial_hash, win, cx)
            },
            update,
            view,
        )
    }
}
