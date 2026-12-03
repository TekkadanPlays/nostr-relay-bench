//! Headless end-to-end integration tests for `anthos-kit` using `kit::testing::HeadlessApp`.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use anthos_kit::prelude_strict::*;
use anthos_kit::testing::HeadlessApp;
use gpui::{point, size};

#[derive(Clone)]
enum CounterMsg {
    Inc,
    OpenDialog,
    CloseDialog,
    ConfirmDialog,
}

struct CounterState {
    count: usize,
    dialog_open: bool,
    confirmed: Arc<AtomicUsize>,
}

#[test]
fn button_click_and_dialog_confirm_close_work_headlessly() {
    let confirmed = Arc::new(AtomicUsize::new(0));
    let confirmed_boot = confirmed.clone();

    let mut app = HeadlessApp::run_program(
        size(px(800.0), px(600.0)),
        move |_, _| {
            (
                CounterState {
                    count: 0,
                    dialog_open: false,
                    confirmed: confirmed_boot,
                },
                Command::none(),
            )
        },
        |state, msg, _, _| {
            match msg {
                CounterMsg::Inc => state.count += 1,
                CounterMsg::OpenDialog => state.dialog_open = true,
                CounterMsg::CloseDialog => state.dialog_open = false,
                CounterMsg::ConfirmDialog => {
                    state.confirmed.fetch_add(1, Ordering::SeqCst);
                    state.dialog_open = false;
                }
            }
            Command::none()
        },
        |state, scope, _win, _cx| {
            VStack::new()
                .p(px(16.0))
                .gap(Space::Md)
                .child(
                    Button::new("inc-btn", format!("Clicks: {}", state.count))
                        .w(px(180.0))
                        .h(px(36.0))
                        .on_click(scope.click(CounterMsg::Inc)),
                )
                .child(
                    Button::new("open-dlg", "Open Confirm Dialog")
                        .w(px(180.0))
                        .h(px(36.0))
                        .on_click(scope.click(CounterMsg::OpenDialog)),
                )
                .child(
                    Dialog::new("confirm-dlg", "Publish Session")
                        .open(state.dialog_open)
                        .description("Confirm broadcasting state changes to all connected peers.")
                        .confirm_label("Publish")
                        .on_open_change(scope.bind(|open| {
                            if open {
                                CounterMsg::OpenDialog
                            } else {
                                CounterMsg::CloseDialog
                            }
                        }))
                        .on_confirm(scope.click(CounterMsg::ConfirmDialog)),
                )
        },
    )
    .expect("boot headless program");

    let initial_sprites = app.text_sprite_count();
    assert!(app.quad_count() > 0);
    assert!(initial_sprites > 0);

    // Click primary increment button at (90, 34).
    app.click(point(px(90.0), px(34.0)));
    app.click(point(px(90.0), px(34.0)));
    // Open Dialog via second button at (90, 76).
    let quads_closed = app.quad_count();
    app.click(point(px(90.0), px(76.0)));
    let quads_open = app.quad_count();
    assert!(
        quads_open > quads_closed,
        "opening R1 modal dialog must paint backdrop + card quads ({quads_open} > {quads_closed})"
    );

    // Hit Escape to close via R1 ModalPortal, then reopen and confirm via Confirm button.
    app.press_key("escape");
    app.click(point(px(90.0), px(76.0)));
    assert!(app.quad_count() > quads_closed);
    let confirm_pt = app
        .scene()
        .quads
        .iter()
        .filter(|q| {
            q.bounds.size.width.0 >= 40.0
                && q.bounds.size.width.0 <= 180.0
                && q.bounds.size.height.0 >= 24.0
                && q.bounds.size.height.0 <= 44.0
                && q.bounds.origin.y.0 > 240.0
        })
        .max_by(|a, b| a.bounds.origin.x.0.total_cmp(&b.bounds.origin.x.0))
        .map(|q| {
            point(
                px(q.bounds.origin.x.0 + q.bounds.size.width.0 * 0.5),
                px(q.bounds.origin.y.0 + q.bounds.size.height.0 * 0.5),
            )
        })
        .expect("locate dialog confirm button quad");
    app.click(confirm_pt);
    assert_eq!(confirmed.load(Ordering::SeqCst), 1);
    assert_eq!(
        app.quad_count(),
        quads_closed,
        "confirming dialog must close modal back to baseline quad count"
    );
    app.advance_clock(Duration::from_millis(16));
}

#[test]
fn tabs_slider_uncontrolled_and_input_typing_render_cleanly() {
    let tab_index = Arc::new(AtomicUsize::new(0));
    let tab_boot = tab_index.clone();

    struct TabsFormView {
        active_tab: usize,
        tab_counter: Arc<AtomicUsize>,
        input_state: Entity<anthos_kit::InputState>,
    }

    impl Render for TabsFormView {
        fn render(
            &mut self,
            _window: &mut Window,
            cx: &mut Context<Self>,
        ) -> impl IntoElement {
            let active = self.active_tab;
            let entity = cx.entity().clone();
            let tc = self.tab_counter.clone();
            VStack::new()
                .p(px(16.0))
                .gap(Space::Md)
                .child(
                    TabsList::new("demo-tabs")
                        .size(ControlSize::Sm)
                        .trigger(
                            TabTrigger::new("tab-0", "overview", "Overview")
                                .active(active == 0),
                        )
                        .trigger(
                            TabTrigger::new("tab-1", "advanced", "Advanced")
                                .active(active == 1),
                        )
                        .on_change(move |idx, _win, app| {
                            tc.store(idx, Ordering::SeqCst);
                            let _ = entity.update(app, |this, cx| {
                                this.active_tab = idx;
                                cx.notify();
                            });
                        }),
                )
                .child(TabsContent::new(active == 0).child(Text::body("Panel Zero")))
                .child(TabsContent::new(active == 1).child(Text::body("Panel One")))
                .child(Slider::new("gain-slider", 0.35).uncontrolled())
                .child(
                    Input::new("room-url")
                        .state(&self.input_state)
                        .placeholder("Paste stream URL..."),
                )
        }
    }

    let mut app = HeadlessApp::new(size(px(900.0), px(600.0)), move |_win, cx| {
        let input_state = cx.new(|cx| anthos_kit::InputState::new(cx));
        cx.new(move |_| TabsFormView {
            active_tab: 0,
            tab_counter: tab_boot,
            input_state,
        })
    })
    .expect("boot tabs view");

    // Click "Advanced" tab trigger (~x=130, y=34).
    app.click(point(px(130.0), px(34.0)));
    assert_eq!(tab_index.load(Ordering::SeqCst), 1);

    // Click input field near bottom and type text via PlatformInputHandler.
    app.click(point(px(120.0), px(155.0)));
    app.type_text("https://example.org/video.mp4");
    app.assert_no_horizontal_overflow();
}

#[test]
fn data_table_media_timeline_and_responsive_png_rasterizer_succeed() {
    use anthos_kit::{DataTable, DataTableColumn};

    let seeked = Arc::new(AtomicBool::new(false));
    let clicked_row = Arc::new(AtomicUsize::new(999));
    let seek_cb = seeked.clone();
    let row_cb = clicked_row.clone();

    struct StudioAuditView {
        seeked: Arc<AtomicBool>,
        clicked_row: Arc<AtomicUsize>,
    }

    impl Render for StudioAuditView {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut Context<Self>,
        ) -> impl IntoElement {
            let seek_flag = self.seeked.clone();
            let row_flag = self.clicked_row.clone();
            VStack::new()
                .size_full()
                .min_w_0()
                .p(px(16.0))
                .gap(Space::Md)
                .child(
                    VideoSurface::new("stage-video")
                        .status(MediaStatus::Playing)
                        .title("Blender Open Movie")
                        .subtitle("1080p • Synced")
                        .w_full()
                        .h(px(180.0)),
                )
                .child(
                    MediaTimeline::new("stage-tl", 42.0, 240.0)
                        .buffered_secs(160.0)
                        .uncontrolled()
                        .on_seek(move |sec, _, _| {
                            if sec >= 0.0 {
                                seek_flag.store(true, Ordering::SeqCst);
                            }
                        }),
                )
                .child(
                    DataTable::with_columns(
                        "peer-grid",
                        vec![
                            DataTableColumn::new("peer", "Peer"),
                            DataTableColumn::new("role", "Role"),
                            DataTableColumn::new("rtt", "RTT"),
                        ],
                        vec![
                            vec!["Host".into(), "Admin".into(), "12ms".into()],
                            vec!["Guest A".into(), "DJ".into(), "28ms".into()],
                        ],
                    )
                    .on_row_click(move |row_idx, _, _| {
                        row_flag.store(row_idx, Ordering::SeqCst);
                    }),
                )
        }
    }

    let mut app = HeadlessApp::new(size(px(1280.0), px(800.0)), move |_, cx| {
        cx.new(|_| StudioAuditView {
            seeked: seek_cb,
            clicked_row: row_cb,
        })
    })
    .expect("boot studio audit");

    app.assert_no_horizontal_overflow();
    assert!(app.text_sprite_count() > 5);

    // Locate painted MediaTimeline track quad dynamically and click it to seek.
    let timeline_pt = app
        .scene()
        .quads
        .iter()
        .find(|q| {
            q.bounds.size.width.0 > 600.0
                && q.bounds.size.height.0 >= 4.0
                && q.bounds.size.height.0 <= 8.0
        })
        .map(|q| {
            point(
                px(q.bounds.origin.x.0 + q.bounds.size.width.0 * 0.5),
                px(q.bounds.origin.y.0 + q.bounds.size.height.0 * 0.5),
            )
        })
        .expect("locate MediaTimeline track quad");
    app.click(timeline_pt);
    assert!(
        seeked.load(Ordering::SeqCst),
        "MediaTimeline click must invoke on_seek"
    );

    // Resize to compact phone 375x720 and assert zero horizontal overflow + valid multi-color PNG output.
    app.resize(size(px(375.0), px(720.0)));
    app.assert_no_horizontal_overflow();

    let out_dir = std::env::temp_dir().join("anthos_kit_e2e_png");
    let png_path = out_dir.join("studio_compact.png");
    app.render_png(&png_path).expect("render_png succeeds");
    let bytes = std::fs::read(&png_path).expect("read rendered png");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(bytes.len() > 512);
    let pixmap = app.render_rgba();
    let unique_samples: std::collections::HashSet<[u8; 4]> = pixmap
        .data()
        .chunks_exact(4)
        .step_by(37)
        .map(|px| [px[0], px[1], px[2], px[3]])
        .collect();
    assert!(
        unique_samples.len() >= 3,
        "rasterized PNG must contain distinct UI colors (found {})",
        unique_samples.len()
    );
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn video_surface_renders_frames_and_evicts_atlas_headlessly() {
    let sink = VideoFrameSink::new();
    let sink_for_boot = sink.clone();

    let mut app = HeadlessApp::run_program(
        size(px(800.0), px(500.0)),
        move |_, cx| {
            let canvas = VideoCanvasView::new(sink_for_boot, cx);
            (canvas, Command::none())
        },
        |_, _: (), _, _| Command::none(),
        |canvas, _scope, _win, _cx| {
            VStack::new().w(px(640.0)).p(px(16.0)).child(
                VideoSurface::new("e2e-video")
                    .status(MediaStatus::Playing)
                    .video_canvas(canvas.clone()),
            )
        },
    )
    .expect("boot headless VideoSurface program");

    let baseline_tiles = app.atlas_tile_count();
    assert_eq!(app.scene().polychrome_sprites.len(), 0);

    // Push 5 sequential 32x18 BGRA frames of distinct colors; verify atlas eviction prevents leaks.
    let colors_bgra: [[u8; 4]; 5] = [
        [20, 30, 230, 255],  // Red
        [20, 220, 40, 255],  // Green
        [240, 60, 30, 255],  // Blue
        [20, 210, 220, 255], // Yellow
        [220, 40, 210, 255], // Magenta
    ];
    for (idx, bgra) in colors_bgra.iter().enumerate() {
        let mut buf = Vec::with_capacity(32 * 18 * 4);
        for _ in 0..(32 * 18) {
            buf.extend_from_slice(bgra);
        }
        sink.submit_bgra(32, 18, buf, idx as u64 * 33);
        app.step_frame();
    }

    assert_eq!(
        app.scene().polychrome_sprites.len(),
        1,
        "latest BGRA video frame must render as a PolychromeSprite"
    );
    assert!(
        app.atlas_tile_count() <= baseline_tiles + 1,
        "window.drop_image must keep CpuSpriteAtlas bounded ({} <= {})",
        app.atlas_tile_count(),
        baseline_tiles + 1
    );

    // Final frame is Magenta [R=210, G=40, B=220] in RGBA output near center of the 640x360 slot.
    let pixmap = app.render_rgba();
    let sample = pixmap.pixel(320, 196).expect("center sample inside pixmap");
    assert!(
        sample.red() > 170 && sample.blue() > 170 && sample.green() < 90,
        "expected Magenta center sample from last frame, got {:?}",
        sample
    );

    // Verify zero-copy Windows DXGI surface descriptor emits PaintSurface in Scene.
    #[cfg(target_os = "windows")]
    {
        sink.submit_dxgi(
            gpui::SharedDxgiSurface {
                id: 77,
                nt_handle: 0xBEEF,
                fence_handle: 0,
                fence_value: 0,
                width: 1280,
                height: 720,
                corner_radii: Default::default(),
                opacity: 1.0,
            },
            165,
        );
        app.step_frame();
        assert_eq!(app.surface_count(), 1);
    }
}

#[derive(Clone)]
enum SemanticMsg {
    SwitchTab(usize),
    EmailChanged(String),
    ToggleAlerts(bool),
    Save,
}

struct SemanticState {
    tab: usize,
    email: String,
    alerts: bool,
    saved: usize,
}

#[test]
fn semantic_queries_drive_buttons_tabs_inputs_and_switches_without_coordinates() {
    let mut app = HeadlessApp::run_program(
        size(px(1080.0), px(720.0)),
        |_, _| {
            (
                SemanticState {
                    tab: 0,
                    email: String::new(),
                    alerts: false,
                    saved: 0,
                },
                Command::none(),
            )
        },
        |state, msg, _, _| {
            match msg {
                SemanticMsg::SwitchTab(idx) => state.tab = idx,
                SemanticMsg::EmailChanged(val) => state.email = val,
                SemanticMsg::ToggleAlerts(val) => state.alerts = val,
                SemanticMsg::Save => state.saved += 1,
            }
            Command::none()
        },
        |state, scope, _, _| {
            AppShell::new("semantic-shell")
                .size_full()
                .top_bar(
                    HeaderBar::new("semantic-hdr")
                        .leading(Text::title("Workspace Preferences"))
                        .trailing(
                            Button::new("save-pref-btn", "Save Profile")
                                .variant(ButtonVariant::Default)
                                .size(ControlSize::Sm)
                                .on_click(scope.click(SemanticMsg::Save)),
                        ),
                )
                .center(
                    VStack::new()
                        .padding(Space::Lg)
                        .gap(Space::Md)
                        .child(
                            TabsList::new("pref-tabs")
                                .size(ControlSize::Sm)
                                .selected(state.tab)
                                .trigger(TabTrigger::new("t-gen", "general", "General"))
                                .trigger(TabTrigger::new("t-not", "notify", "Notifications"))
                                .on_change(scope.bind(SemanticMsg::SwitchTab)),
                        )
                        .child(
                            TabsContent::new(state.tab == 0).child(
                                Field::new()
                                    .child(FieldLabel::new("Contact Email"))
                                    .child(
                                        Input::new("email-in")
                                            .aria_label("Contact Email")
                                            .placeholder("alice@example.com")
                                            .on_change(scope.bind(SemanticMsg::EmailChanged)),
                                    ),
                            ),
                        )
                        .child(
                            TabsContent::new(state.tab == 1).child(
                                HStack::new()
                                    .justify(StackJustify::Between)
                                    .child(Text::label("Desktop Alerts"))
                                    .child(
                                        Switch::new("alerts-sw")
                                            .aria_label("Desktop Alerts")
                                            .checked(state.alerts)
                                            .on_change(scope.bind(SemanticMsg::ToggleAlerts)),
                                    ),
                            ),
                        )
                        .child(Text::caption(format!(
                            "Status: saved={} email={} alerts={}",
                            state.saved, state.email, state.alerts
                        ))),
                )
        },
    )
    .expect("boot semantic query app");

    app.assert_clean_layout();
    app.expect_text("Workspace Preferences");

    let a11y_json = app.a11y_tree_json().expect("a11y tree json must be populated");
    assert!(a11y_json.contains("Save Profile"));

    // Drive Input without hardcoded pixel coordinates.
    app.fill_input("Contact Email", "dev@anthos.rs")
        .expect("fill input semantically");
    app.expect_text("email=dev@anthos.rs");

    // Switch tab semantically, toggle Switch, and click Save Button.
    app.click_tab("Notifications")
        .expect("click Notifications tab");
    app.expect_text("Desktop Alerts");

    app.click_role(gpui::Role::Switch, "Desktop Alerts")
        .expect("toggle Desktop Alerts switch");
    app.expect_text("alerts=true");

    app.click_button("Save Profile")
        .expect("click Save Profile button");
    app.expect_text("saved=1");
    app.assert_clean_layout();
}

#[test]
fn layout_auditor_catches_nested_card_soup_and_crowded_headers_and_renders_contact_sheet() {
    use anthos_kit::testing::AuditKind;

    // 1) Sloppy UI with 9 header buttons + 3-deep nested bordered Surface cards triggers warnings.
    let sloppy_app = HeadlessApp::run_program(
        size(px(1280.0), px(800.0)),
        |_, _| ((), Command::none()),
        |_, _: (), _, _| Command::none(),
        move |_, _, _, _| {
            AppShell::new("sloppy-shell")
                .size_full()
                .top_bar(
                    HeaderBar::new("sloppy-hdr-inner")
                        .leading(Text::title("Crowded"))
                        .trailing(Button::new("hb0", "One").size(ButtonSize::Xs))
                        .trailing(Button::new("hb1", "Two").size(ButtonSize::Xs))
                        .trailing(Button::new("hb2", "Three").size(ButtonSize::Xs))
                        .trailing(Button::new("hb3", "Four").size(ButtonSize::Xs))
                        .trailing(Button::new("hb4", "Five").size(ButtonSize::Xs))
                        .trailing(Button::new("hb5", "Six").size(ButtonSize::Xs))
                        .trailing(Button::new("hb6", "Seven").size(ButtonSize::Xs))
                        .trailing(Button::new("hb7", "Eight").size(ButtonSize::Xs))
                        .trailing(Button::new("hb8", "Nine").size(ButtonSize::Xs)),
                )
                .center(
                    VStack::new().padding(Space::Md).child(
                        Surface::card().child(
                            Surface::card().child(
                                Surface::card().child(Text::body("Deeply Nested Card")),
                            ),
                        ),
                    ),
                )
        },
    )
    .expect("boot sloppy layout");

    let report = sloppy_app.audit_layout();
    assert!(
        report.findings.iter().any(|f| f.kind == AuditKind::HeaderCrowding),
        "expected HeaderCrowding finding, got {:?}",
        report.findings
    );
    assert!(
        report.findings.iter().any(|f| f.kind == AuditKind::NestedCardSoup),
        "expected NestedCardSoup finding (nested_card_depth={}), got {:?}; large quads={:?}",
        report.nested_card_depth,
        report.findings,
        sloppy_app
            .scene()
            .quads
            .iter()
            .filter(|q| q.bounds.size.width.0 >= 64.0 && q.bounds.size.height.0 >= 30.0)
            .map(|q| (
                q.bounds.size.width.0,
                q.bounds.size.height.0,
                q.border_widths.top.0,
                q.border_color.a,
                q.background.as_solid().map(|c| c.a),
            ))
            .collect::<Vec<_>>()
    );

    // 2) Clean UI renders 2x2 contact sheet + .audit.json with zero errors/warnings.
    let mut clean_app = HeadlessApp::run_program(
        size(px(1280.0), px(800.0)),
        |_, _| (0usize, Command::none()),
        |st, val: usize, _, _| {
            *st = val;
            Command::none()
        },
        |st, scope, _, _| {
            AppShell::new("clean-shell")
                .size_full()
                .top_bar(
                    HeaderBar::new("clean-hdr")
                        .leading(Text::title("Anthos Kit Reference"))
                        .trailing(
                            Button::new("clean-action", "Deploy")
                                .variant(ButtonVariant::Default)
                                .size(ButtonSize::Xs)
                                .on_click(scope.click(*st + 1)),
                        ),
                )
                .center(
                    VStack::new()
                        .padding(Space::Lg)
                        .gap(Space::Md)
                        .child(Heading::h2("Clean Layout Surface"))
                        .child(
                            Surface::card()
                                .title("Telemetry Summary")
                                .child(Text::body("All layout invariants green across 4 viewports.")),
                        ),
                )
        },
    )
    .expect("boot clean app");

    let sheet_path = std::env::temp_dir().join("anthos_kit_wave1_test_sheet.png");
    let summary = clean_app
        .render_contact_sheet(&sheet_path)
        .expect("render 2x2 contact sheet");
    assert_eq!(summary.panels.len(), 4);
    assert_eq!(summary.total_errors, 0, "expected 0 errors in clean sheet: {summary:?}");
    let png_bytes = std::fs::read(&sheet_path).expect("read contact sheet png");
    assert!(png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
    assert!(std::path::Path::new(&summary.json_path).exists());
    let _ = std::fs::remove_file(&sheet_path);
    let _ = std::fs::remove_file(&summary.json_path);
}

#[test]
fn subscriptions_file_dialogs_clipboard_router_history_and_storage_work_end_to_end() {
    use std::path::PathBuf;
    use std::time::Duration;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Route {
        Home,
        Settings,
        Confirm,
    }

    struct Wave2Model {
        ticks: usize,
        polling: bool,
        picked: Vec<PathBuf>,
        clipboard_value: String,
        router: Router<Route>,
        history: History<i32>,
        storage: AppStorage,
    }

    #[derive(Clone)]
    enum SubMsg {
        Tick,
        TogglePolling,
        Browse,
        PickedFiles(Vec<PathBuf>),
        CopyAndReadClipboard,
        OpenSettings,
        GoBack,
        IncrementHistory,
    }

    let storage = AppStorage::memory();
    storage.set("volume", &75_u32).expect("storage set");
    assert_eq!(storage.get::<u32>("volume"), Some(75));
    storage.remove("volume").expect("storage remove");
    assert_eq!(storage.get::<u32>("volume"), None);

    let mut router = Router::new(Route::Home);
    router.navigate(Route::Settings);
    assert_eq!(router.current(), &Route::Settings);
    router.open_modal(Route::Confirm);
    assert!(router.back(), "back closes modal first");
    assert_eq!(router.current(), &Route::Settings);
    assert!(router.back(), "second back returns to Home");
    assert_eq!(router.current(), &Route::Home);
    assert!(router.forward(), "forward returns to Settings");
    assert_eq!(router.current(), &Route::Settings);

    let mut history = History::new(10_i32, 8);
    history.push(20);
    history.push_coalesced(25, 1);
    assert_eq!(*history.current(), 25);
    assert!(history.undo());
    assert_eq!(*history.current(), 20);
    assert!(history.redo());
    assert_eq!(*history.current(), 25);

    let mut app = HeadlessApp::run_program_with_subscriptions(
        size(px(960.0), px(640.0)),
        |_win, cx| {
            ShortcutRegistry::ensure(cx).register(
                ShortcutSpec::new("cmd-k", "Command Palette", "cmd-k"),
            );
            (
                Wave2Model {
                    ticks: 0,
                    polling: true,
                    picked: Vec::new(),
                    clipboard_value: String::new(),
                    router: Router::new(Route::Home),
                    history: History::new(1, 8),
                    storage: AppStorage::memory(),
                },
                Command::none(),
            )
        },
        |model, msg, _win, cx| match msg {
            SubMsg::Tick => {
                model.ticks += 1;
                Command::none()
            }
            SubMsg::TogglePolling => {
                model.polling = !model.polling;
                Command::none()
            }
            SubMsg::Browse => Command::pick_files(
                FileDialogOptions::new().prompt("Choose Media"),
                SubMsg::PickedFiles,
            ),
            SubMsg::PickedFiles(paths) => {
                model.picked = paths;
                Command::none()
            }
            SubMsg::CopyAndReadClipboard => {
                write_clipboard_text("invite-42", cx);
                model.clipboard_value = read_clipboard_text(cx).unwrap_or_default();
                Command::none()
            }
            SubMsg::OpenSettings => {
                model.router.navigate(Route::Settings);
                Command::none()
            }
            SubMsg::GoBack => {
                model.router.back();
                Command::none()
            }
            SubMsg::IncrementHistory => {
                let next = model.history.current() + 1;
                model.history.push(next);
                let _ = model.storage.set("hist", model.history.current());
                Command::none()
            }
        },
        |model| {
            if model.polling {
                Subscription::interval("tick-timer", Duration::from_millis(100), || SubMsg::Tick)
            } else {
                Subscription::none()
            }
        },
        |model, scope, _win, _cx| {
            let route_label = match model.router.current() {
                Route::Home => "Route: Home",
                Route::Settings => "Route: Settings",
                Route::Confirm => "Route: Confirm",
            };
            let picked_label = model
                .picked
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "No file".to_string());
            VStack::new()
                .padding(Space::Lg)
                .gap(Space::Md)
                .child(Heading::h2(format!("Ticks: {}", model.ticks)))
                .child(Text::body(route_label))
                .child(Text::body(picked_label))
                .child(Text::body(format!("Clipboard: {}", model.clipboard_value)))
                .child(
                    HStack::new()
                        .gap(Space::Sm)
                        .child(
                            Button::new("toggle-poll", "Toggle Polling")
                                .on_click(scope.click(SubMsg::TogglePolling)),
                        )
                        .child(
                            Button::new("browse-btn", "Browse Media")
                                .on_click(scope.click(SubMsg::Browse)),
                        )
                        .child(
                            Button::new("clip-btn", "Sync Clipboard")
                                .on_click(scope.click(SubMsg::CopyAndReadClipboard)),
                        )
                        .child(
                            Button::new("nav-btn", "Go Settings")
                                .on_click(scope.click(SubMsg::OpenSettings)),
                        )
                        .child(
                            Button::new("back-btn", "Go Back")
                                .on_click(scope.click(SubMsg::GoBack)),
                        )
                        .child(
                            Button::new("hist-btn", "Save History")
                                .on_click(scope.click(SubMsg::IncrementHistory)),
                        ),
                )
        },
    )
    .expect("boot wave2a app");

    app.expect_text("Ticks: 0");
    app.advance_clock(Duration::from_millis(100));
    app.expect_text("Ticks: 1");
    app.advance_clock(Duration::from_millis(100));
    app.expect_text("Ticks: 2");

    app.click_button("Toggle Polling").expect("click Toggle Polling");
    app.advance_clock(Duration::from_millis(100));
    app.advance_clock(Duration::from_millis(100));
    app.expect_text("Ticks: 2");

    app.queue_file_dialog(Some(vec![PathBuf::from("C:/Media/clip.mp4")]));
    app.click_button("Browse Media").expect("click Browse Media");
    app.expect_text("C:/Media/clip.mp4");

    app.click_button("Sync Clipboard").expect("click Sync Clipboard");
    app.expect_text("Clipboard: invite-42");

    app.click_button("Go Settings").expect("click Go Settings");
    app.expect_text("Route: Settings");
    app.click_button("Go Back").expect("click Go Back");
    app.expect_text("Route: Home");

    app.click_button("Save History").expect("click Save History");
    app.assert_clean_layout();
}

#[test]
fn file_drop_async_image_avatar_audio_webview_and_desktop_tray_work_headlessly() {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    const PNG_1X1_DATA_URI: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    const SAMPLE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/></svg>"#;

    struct Wave2BModel {
        dropped: Vec<String>,
        dialog_open: bool,
        webview_host: Rc<RefCell<dyn WebViewHost>>,
        audio: AudioOutputSink,
        media: MockMediaBackend,
    }

    #[derive(Clone)]
    enum Msg {
        Dropped(Vec<PathBuf>),
        OpenDialog,
        CloseDialog,
        NotifyAndTray,
    }

    let recorder = RecordingWebViewHost::new();
    let recorder_probe = recorder.clone();
    let host_dyn: Rc<RefCell<dyn WebViewHost>> = Rc::new(RefCell::new(recorder));

    let mut app = HeadlessApp::run_program(
        size(px(1024.0), px(720.0)),
        move |_win, cx| {
            SystemTrayModel::ensure_tray(cx).set_headless(true);
            (
                Wave2BModel {
                    dropped: Vec::new(),
                    dialog_open: false,
                    webview_host: host_dyn,
                    audio: AudioOutputSink::headless(),
                    media: MockMediaBackend::new(Some(120_000)),
                },
                Command::none(),
            )
        },
        |model, msg, win, cx| match msg {
            Msg::Dropped(paths) => {
                model.dropped = paths.into_iter().map(|p| p.display().to_string()).collect();
                Command::none()
            }
            Msg::OpenDialog => {
                model.dialog_open = true;
                Command::none()
            }
            Msg::CloseDialog => {
                model.dialog_open = false;
                Command::none()
            }
            Msg::NotifyAndTray => {
                model.audio.push_interleaved_f32(&[0.5, 0.5, 0.5, 0.5], 48_000, 1);
                model.audio.set_volume(0.5);
                let stereo = model.audio.drain_stereo_frames(2);
                assert_eq!(stereo.len(), 4);
                assert!((stereo[0] - 0.25).abs() < 1e-4);

                model.media.dispatch(MediaCommand::Load("https://youtu.be/dQw4w9WgXcQ".into()));
                model.media.dispatch(MediaCommand::Play);
                assert!(model.media.snapshot().playing);

                send_desktop_notification(
                    DesktopNotification::new("Room Ready", "Guest joined session").warning(),
                    cx,
                );
                let tray = SystemTrayModel::ensure_tray(cx);
                tray.show();
                tray.push_simulated_action("tray.play_pause");
                set_window_taskbar_attention(win, TaskbarAttention::ProgressPercent(65), cx);
                Command::none()
            }
        },
        |model, scope, _win, _cx| {
            let drop_summary = if model.dropped.is_empty() {
                "Drop Ready".to_string()
            } else {
                format!("Dropped: {}", model.dropped.join(", "))
            };
            FileDropArea::new("root-drop")
                .on_drop(scope.bind(Msg::Dropped))
                .child(
                    VStack::new()
                        .padding(Space::Lg)
                        .gap(Space::Md)
                        .child(Heading::h2("Wave 2B Integration Stage"))
                        .child(Text::body(drop_summary))
                        .child(
                            HStack::new()
                                .gap(Space::Sm)
                                .align(StackAlign::Center)
                                .child(
                                    AsyncImage::new("thumb-valid", PNG_1X1_DATA_URI)
                                        .alt("Valid PNG thumbnail")
                                        .size(px(48.0)),
                                )
                                .child(
                                    AsyncImage::path("thumb-missing", "nonexistent_preview_missing.png")
                                        .fallback_label("No Poster")
                                        .size(px(72.0))
                                        .h(px(48.0)),
                                )
                                .child(
                                    SvgPicture::from_svg_str("badge-svg", SAMPLE_SVG)
                                        .size(px(32.0))
                                        .alt("Vector ring"),
                                )
                                .child(
                                    Avatar::new("MS")
                                        .src(PNG_1X1_DATA_URI)
                                        .with_control_size(ControlSize::Md),
                                )
                                .child(
                                    Button::new("open-dlg-btn", "Open Overlay")
                                        .on_click(scope.click(Msg::OpenDialog)),
                                )
                                .child(
                                    Button::new("notify-tray-btn", "Trigger Tray Audio")
                                        .on_click(scope.click(Msg::NotifyAndTray)),
                                ),
                        )
                        .child(
                            WebViewSurface::new("watch-web", "https://youtu.be/dQw4w9WgXcQ?t=15")
                                .title("Watch Party Embed")
                                .aspect_ratio(Some(16.0 / 9.0))
                                .w(px(480.0))
                                .host(model.webview_host.clone()),
                        )
                        .child(
                            Dialog::new("occlude-dlg", "Overlay Check")
                                .open(model.dialog_open)
                                .description("Dialog hides underlying WebView host.")
                                .confirm_label("Done")
                                .on_open_change(scope.bind(|open| {
                                    if open {
                                        Msg::OpenDialog
                                    } else {
                                        Msg::CloseDialog
                                    }
                                }))
                                .on_confirm(scope.click(Msg::CloseDialog)),
                        ),
                )
        },
    )
    .expect("boot wave2b app");

    // 1) Initial WebViewSurface synced non-zero bounds, embed URL, and `visible == true`.
    app.expect_text("Watch Party Embed");
    let initial_wv = recorder_probe.snapshot();
    assert!(initial_wv.visible, "WebViewSurface must initially be visible: {initial_wv:?}");
    assert!(initial_wv.bounds.width >= 400.0 && initial_wv.bounds.height >= 200.0);
    assert!(initial_wv.url.contains("youtube.com/embed/dQw4w9WgXcQ"));

    // 2) Drop files on window center through FileDropArea.
    app.drop_files_on_center([PathBuf::from("C:/Videos/trailer.mp4")]);
    app.expect_text("Dropped: C:/Videos/trailer.mp4");

    // 3) Trigger AudioOutputSink + MockMediaBackend + DesktopNotification + SystemTrayModel.
    app.click_button("Trigger Tray Audio").expect("click Trigger Tray Audio");
    app.update_app(|cx| {
        let tray = SystemTrayModel::ensure_tray(cx);
        assert!(tray.visible);
        assert_eq!(tray.attention, TaskbarAttention::ProgressPercent(65));
        assert_eq!(tray.recent_notifications.len(), 1);
        assert_eq!(tray.drain_triggered_actions(), vec![SharedString::from("tray.play_pause")]);
    });

    // 4) Open Dialog -> OverlayHost active -> WebViewSurface hides (`effective_visible == false`), then close -> restores `true`.
    app.click_button("Open Overlay").expect("click Open Overlay");
    app.expect_text("Overlay Check");
    let occluded_wv = recorder_probe.snapshot();
    assert!(
        !occluded_wv.visible,
        "WebViewSurface must hide when OverlayHost dialog is open: {occluded_wv:?}"
    );
    app.press_key("escape");
    app.expect_text("Watch Party Embed");
    let restored_wv = recorder_probe.snapshot();
    assert!(
        restored_wv.visible,
        "WebViewSurface must restore visibility after overlay closes: {restored_wv:?}"
    );
    app.assert_clean_layout();
}

#[test]
fn spatial_panes_scrim_floating_hud_icon_button_domain_moods_and_bound_form_work_cleanly() {
    struct Wave3Model {
        muted: bool,
        inspector_collapsed: bool,
        schema: FormSchema,
        form: FormState,
    }

    #[derive(Clone)]
    enum Msg {
        ToggleMute,
        ToggleInspector,
        SetStreamUrl(String),
        SubmitForm,
    }

    let mut app = HeadlessApp::run_program(
        size(px(1100.0), px(720.0)),
        |_win, cx| {
            Theme::apply_mood(DomainMood::CinemaStage, cx);
            let schema = FormSchema::new().field(
                "stream_url",
                [
                    Rule::required("Stream URL is required"),
                    Rule::url("Enter a valid http(s) stream URL"),
                ],
            );
            (
                Wave3Model {
                    muted: false,
                    inspector_collapsed: false,
                    schema,
                    form: FormState::new(),
                },
                Command::none(),
            )
        },
        |model, msg, _win, _cx| match msg {
            Msg::ToggleMute => {
                model.muted = !model.muted;
                Command::none()
            }
            Msg::ToggleInspector => {
                model.inspector_collapsed = !model.inspector_collapsed;
                Command::none()
            }
            Msg::SetStreamUrl(url) => {
                model.form.set_value("stream_url", url);
                Command::none()
            }
            Msg::SubmitForm => {
                let _ = model.form.submit(&model.schema);
                Command::none()
            }
        },
        |model, scope, _win, _cx| {
            let stage_pane = Pane::new("w3-stage-pane")
                .tone(PaneTone::Sunken)
                .header_title("Cinema Stage")
                .header_trailing(
                    IconButton::new("w3-inspector-btn", Lucide::PanelRight, "Toggle Inspector")
                        .with_control_size(ControlSize::Sm)
                        .active(!model.inspector_collapsed)
                        .on_click(scope.click(Msg::ToggleInspector)),
                )
                .child(
                    VStack::new()
                        .flex_1()
                        .min_h(px(220.0))
                        .justify(StackJustify::Between)
                        .child(
                            Scrim::top("w3-top-scrim")
                                .child(Text::body("Cosmo Cinema — 1080p Live")),
                        )
                        .child(
                            Scrim::bottom("w3-bot-scrim").child(
                                HStack::new()
                                    .justify(StackJustify::Between)
                                    .align(StackAlign::Center)
                                    .child(
                                        FloatingHud::new("w3-hud")
                                            .pill(true)
                                            .child(
                                                IconButton::new(
                                                    "w3-mute-btn",
                                                    if model.muted {
                                                        Lucide::VolumeX
                                                    } else {
                                                        Lucide::Volume2
                                                    },
                                                    "Mute audio",
                                                )
                                                .with_control_size(ControlSize::Sm)
                                                .active(model.muted)
                                                .shortcut("M")
                                                .on_click(scope.click(Msg::ToggleMute)),
                                            )
                                            .child(Text::caption(if model.muted {
                                                "Muted"
                                            } else {
                                                "Audio Active"
                                            })),
                                    ),
                            ),
                        ),
                );

            let inspector_pane = Pane::new("w3-inspector-pane")
                .tone(PaneTone::Sidebar)
                .border_left(true)
                .header_title("Stream Config")
                .body_padding(Space::Md)
                .body_gap(Space::Md)
                .child(
                    BoundField::new(
                        "stream_url",
                        "Stream Endpoint",
                        Text::body(if model.form.value("stream_url").is_empty() {
                            "No URL set".to_string()
                        } else {
                            model.form.value("stream_url").to_string()
                        }),
                    )
                    .required(true)
                    .description("Public MP4, HLS, or WebView URL.")
                    .bind_error(&model.form, &model.schema),
                )
                .child(
                    HStack::new()
                        .gap(Space::Sm)
                        .child(
                            Button::new("w3-submit-btn", "Validate Stream")
                                .size(ControlSize::Sm)
                                .on_click(scope.click(Msg::SubmitForm)),
                        )
                        .child(
                            Button::new("w3-fill-btn", "Fill Valid URL")
                                .size(ControlSize::Sm)
                                .variant(ButtonVariant::Outline)
                                .on_click(scope.click(Msg::SetStreamUrl(
                                    "https://media.anthos.rs/bbb.mp4".to_string(),
                                ))),
                        ),
                );

            AppShell::new("w3-shell").size_full().child(
                SplitPane::horizontal("w3-split", stage_pane, inspector_pane)
                    .ratio(0.68)
                    .secondary_collapsed(model.inspector_collapsed),
            )
        },
    )
    .expect("boot wave3 app");

    // 1) Click IconButton via mandatory accessible label.
    app.expect_text("Audio Active");
    app.click_button("Mute audio").expect("click IconButton by aria_label");
    app.expect_text("Muted");

    // 2) Trigger validation error via FormState::submit -> clear via valid URL.
    app.click_button("Validate Stream").expect("click Validate Stream");
    app.expect_text("Stream URL is required");
    app.click_button("Fill Valid URL").expect("click Fill Valid URL");
    app.expect_text("https://media.anthos.rs/bbb.mp4");
    app.assert_clean_layout();

    // 3) Switch to Light appearance and verify clean layout + zero contrast errors.
    app.set_appearance(Appearance::Light);
    app.assert_clean_layout();

    // 4) Resize to compact mobile viewport (SplitPane auto-stacks vertically cleanly) & test collapse.
    app.resize(size(px(375.0), px(720.0)));
    app.assert_no_horizontal_overflow();

    app.resize(size(px(1100.0), px(720.0)));
    app.click_button("Toggle Inspector").expect("collapse inspector pane");
    app.assert_clean_layout();
}

#[test]
fn bundled_fonts_and_pointer_click_focus_discipline_work_headlessly() {
    #[derive(Clone)]
    enum Msg {
        Query(String),
        Note(String),
        ResetQuery,
    }
    struct Model {
        query: String,
        note: String,
    }

    let mut app = HeadlessApp::run_program(
        size(px(720.0), px(420.0)),
        |_, _| (Model { query: "seed".into(), note: String::new() }, Command::none()),
        |m, msg, _, _| {
            match msg {
                Msg::Query(v) => m.query = v,
                Msg::Note(v) => m.note = v,
                Msg::ResetQuery => m.query.clear(),
            }
            Command::none()
        },
        |m, scope, _, _| {
            VStack::new()
                .padding(Space::Md)
                .gap(Space::Sm)
                .child(Heading::h1("The Joke Tax Chronicles"))
                .child(Blockquote::new("Quoted italic passage"))
                .child(InlineCode::new("let x = 42;"))
                .child(
                    SearchInput::new("w1-search")
                        .value(m.query.clone())
                        .placeholder("Filter controls...")
                        .on_change(scope.bind(Msg::Query)),
                )
                .child(
                    Input::new("w1-note")
                        .value(m.note.clone())
                        .placeholder("Field note...")
                        .on_change(scope.bind(Msg::Note)),
                )
                .child(
                    Button::new("w1-clear-btn", "Reset Query")
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Outline)
                        .on_click(scope.click(Msg::ResetQuery)),
                )
        },
    )
    .expect("boot wave1 app");

    let fonts = app.update_app(|cx| {
        cx.text_system()
            .all_font_names()
            .into_iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    });
    assert!(
        fonts.iter().any(|n| n == "Geist"),
        "expected bundled `Geist` font, got: {fonts:?}"
    );
    assert!(
        fonts.iter().any(|n| n == "Geist Mono"),
        "expected bundled `Geist Mono` font, got: {fonts:?}"
    );

    // Verify DirectWrite resolves distinct FontIds across Regular (400), Medium (500), SemiBold (600), and Bold (700).
    let (id_400, id_500, id_600, id_700, mono_400, mono_600) = app.update_app(|cx| {
        let ts = cx.text_system();
        let make = |fam: &str, w| gpui::Font {
            family: fam.into(),
            weight: w,
            ..gpui::Font::default()
        };
        (
            ts.resolve_font(&make("Geist", gpui::FontWeight::NORMAL)),
            ts.resolve_font(&make("Geist", gpui::FontWeight::MEDIUM)),
            ts.resolve_font(&make("Geist", gpui::FontWeight::SEMIBOLD)),
            ts.resolve_font(&make("Geist", gpui::FontWeight::BOLD)),
            ts.resolve_font(&make("Geist Mono", gpui::FontWeight::NORMAL)),
            ts.resolve_font(&make("Geist Mono", gpui::FontWeight::SEMIBOLD)),
        )
    });
    assert_ne!(id_400, id_500, "Geist 400 and 500 must resolve distinct faces");
    assert_ne!(id_500, id_600, "Geist 500 and 600 must resolve distinct faces");
    assert_ne!(id_600, id_700, "Geist 600 and 700 must resolve distinct faces");
    assert_ne!(mono_400, mono_600, "Geist Mono 400 and 600 must resolve distinct faces");

    // Pointer clicking SearchInput must keep 12.5px font and compact centered caret (<= 16px) inside 28px box.
    app.click_role(gpui::Role::TextInput, "Filter controls...")
        .expect("focus SearchInput");
    let search_input_span = app
        .audit_inputs()
        .first()
        .copied()
        .expect("captured SearchInput AuditInputSpan");
    assert!(
        (search_input_span.font_px - 12.5).abs() < 0.2,
        "SearchInput (Sm) must shape at 12.5px, got {:.2}",
        search_input_span.font_px
    );
    assert!(
        search_input_span.caret_px <= 16.0,
        "SearchInput (Sm) caret must be compact (<= 16px), got {:.2}",
        search_input_span.caret_px
    );

    // Pointer clicking a TextInput must NOT assert keyboard `:focus-visible` halo.
    let shadows_before = app.scene().shadows.len();
    app.click_role(gpui::Role::TextInput, "Field note...")
        .expect("pointer click Input");
    assert_eq!(
        app.scene().shadows.len(),
        shadows_before,
        "pointer-clicking Input must not add an outer focus halo shadow"
    );

    // Controlled empty value resets SearchInput cleanly.
    app.expect_text("seed");
    app.click_button("Reset Query").expect("click Reset Query");
    app.assert_clean_layout();

    // Verify LayoutAuditor catches oversized input text inside a compact field.
    let bad_app = HeadlessApp::run_program(
        size(px(420.0), px(120.0)),
        |_, _| ((), Command::none()),
        |_, _: (), _, _| Command::none(),
        |_, _, _, _| {
            VStack::new().padding(Space::Md).child(
                Input::new("oversized-input")
                    .small()
                    .text_size(px(20.0))
                    .placeholder("Too big"),
            )
        },
    )
    .expect("boot oversized input audit test");
    let bad_report = bad_app.audit_layout();
    assert!(
        bad_report
            .findings
            .iter()
            .any(|f| f.kind == anthos_kit::testing::AuditKind::OversizedInputTypography),
        "expected AuditKind::OversizedInputTypography finding, got: {:?}",
        bad_report.findings
    );
}

#[test]
fn resource_view_and_composer_work_headlessly() {
    #[derive(Clone)]
    enum Msg {
        Retry,
        Submit(ComposerSubmission),
    }
    struct State {
        res: AsyncResource<Vec<String>>,
        submitted: Vec<String>,
    }

    let mut app = HeadlessApp::run_program(
        size(px(800.0), px(600.0)),
        |_, _| {
            (
                State {
                    res: AsyncResource::failed("503 gateway timeout"),
                    submitted: Vec::new(),
                },
                Command::none(),
            )
        },
        |m, msg, _, _| {
            match msg {
                Msg::Retry => {
                    m.res.finish_ok(vec!["Deployed edge node".to_string()]);
                }
                Msg::Submit(sub) => {
                    m.submitted.push(sub.text);
                }
            }
            Command::none()
        },
        |m, scope, _, _| {
            let submitted = m.submitted.clone();
            VStack::new()
                .padding(Space::Md)
                .gap(Space::Md)
                .child(
                    ResourceView::new("w2-res", &m.res)
                        .loading_label("Loading feed...")
                        .on_retry(scope.emit(Msg::Retry))
                        .when_ready(move |items, _, _| {
                            VStack::new()
                                .gap(Space::Xs)
                                .children(items.iter().map(|it| Text::body(it.clone())))
                                .into_any_element()
                        }),
                )
                .child(
                    Composer::new("w2-composer")
                        .suggestions([
                            ComposerSuggestion::mention("alice", "alice").description("Infra Lead"),
                            ComposerSuggestion::command("deploy", "deploy", "Push rollout"),
                        ])
                        .on_submit(scope.bind(Msg::Submit)),
                )
                .children(submitted.into_iter().map(|s| Text::body(format!("Sent: {s}"))))
        },
    )
    .expect("boot wave2 headless app");

    // 1) AsyncResource failed state shows Retry button -> transitions to Ready content.
    app.expect_text("503 gateway timeout");
    app.click_button("Retry").expect("click Retry");
    app.expect_text("Deployed edge node");

    // 2) Focus Composer, type "@al", select suggestion with Enter, then submit with Enter.
    app.click_role(gpui::Role::TextInput, "Message or type / for commands")
        .expect("focus Composer");
    app.type_text("Hi @al");
    app.expect_text("Infra Lead");
    app.press_key("enter");
    app.expect_text("Hi @alice ");
    app.press_key("enter");
    app.expect_text("Sent: Hi @alice");
    app.assert_clean_layout();
}

#[test]
fn virtualized_datatable_and_dock_tear_off_work_headlessly() {
    let rows: Vec<Vec<gpui::SharedString>> = (0..100_000usize)
        .map(|i| {
            vec![
                format!("ROW-{i:06}").into(),
                format!("worker-{:03}", i % 64).into(),
                format!("{:.2}ms", (i % 97) as f32 * 0.15).into(),
            ]
        })
        .collect();

    let dt_app = HeadlessApp::run_program(
        size(px(760.0), px(420.0)),
        move |_, _| (rows, Command::none()),
        |_, _: (), _, _| Command::none(),
        |rows, _, _, _| {
            VStack::new().padding(Space::Md).child(
                DataTable::with_columns(
                    "w3-vtable",
                    vec![
                        DataTableColumn::new("id", "ID")
                            .width(px(120.0))
                            .pinned_left(true),
                        DataTableColumn::new("node", "Node").width(px(180.0)),
                        DataTableColumn::new("lat", "Latency"),
                    ],
                    rows.clone(),
                )
                .resizable_columns(true)
                .virtualized(px(220.0)),
            )
        },
    )
    .expect("boot virtualized DataTable test");

    dt_app.expect_text("0 of 100000 row(s) selected.");
    dt_app.expect_text("ROW-000000");
    assert!(
        dt_app.a11y_nodes().len() < 80,
        "100k virtualized DataTable must only instantiate visible slice, got {} nodes",
        dt_app.a11y_nodes().len()
    );
    dt_app.assert_clean_layout();

    // Test DockArea Pop Out Panel tear-off button.
    let popped = Arc::new(AtomicBool::new(false));
    let popped_cb = popped.clone();
    let mut dock_app = HeadlessApp::new(size(px(720.0), px(420.0)), move |_, cx| {
        let tree = cx.new(|_| PaneTree::single(["editor", "inspector"]));
        struct DockHost {
            tree: gpui::Entity<PaneTree>,
            popped: Arc<AtomicBool>,
        }
        impl gpui::Render for DockHost {
            fn render(
                &mut self,
                _win: &mut gpui::Window,
                _cx: &mut gpui::Context<Self>,
            ) -> impl IntoElement {
                let p_flag = self.popped.clone();
                DockArea::new(
                    "w3-dock",
                    self.tree.clone(),
                    |pid| DockPanelInfo::new(pid.0.clone()).closable(true),
                    |pid, _, _| {
                        VStack::new()
                            .padding(Space::Md)
                            .child(Text::body(format!("Panel: {}", pid.0)))
                            .into_any_element()
                    },
                )
                .allow_drag_docking(true)
                .on_tear_off(move |pid, _, _| {
                    if pid.0 == "editor" {
                        p_flag.store(true, Ordering::SeqCst);
                    }
                })
            }
        }
        cx.new(|_| DockHost {
            tree,
            popped: popped_cb,
        })
    })
    .expect("boot DockArea test");

    dock_app.expect_text("Panel: editor");
    dock_app
        .click_button("Pop Out Panel")
        .expect("click Pop Out Panel");
    assert!(popped.load(Ordering::SeqCst), "expected on_tear_off to fire");
    dock_app.expect_text("Panel: inspector");
    dock_app.assert_clean_layout();
}

#[test]
fn selection_area_drag_select_and_clipboard_copy_work_headlessly() {
    let mut app = HeadlessApp::run_program(
        size(px(640.0), px(360.0)),
        |_, _| ((), Command::none()),
        |_, _: (), _, _| Command::none(),
        |_, _, _, _| {
            SelectionArea::new("e2e-sel-area")
                .p(px(16.0))
                .child(
                    VStack::new()
                        .gap(Space::Md)
                        .child(Paragraph::new("First selectable paragraph in Anthos."))
                        .child(Text::body("Second selectable line for Ctrl+A copy.")),
                )
        },
    )
    .expect("boot SelectionArea test");

    app.expect_text("First selectable paragraph in Anthos.");
    app.expect_text("Second selectable line for Ctrl+A copy.");

    // Drag across the first paragraph and copy with Ctrl+C.
    app.drag(point(px(18.0), px(24.0)), point(px(140.0), px(24.0)));
    app.press_key("ctrl-c");
    let copied_slice = app
        .update_app(|cx| cx.read_from_clipboard().and_then(|c| c.text()))
        .unwrap_or_default();
    assert!(
        !copied_slice.is_empty() && "First selectable paragraph in Anthos.".contains(copied_slice.trim()),
        "expected drag selection clipboard slice, got {copied_slice:?}"
    );

    // Select all across blocks with Ctrl+A and copy with Ctrl+C.
    app.press_key("ctrl-a");
    app.press_key("ctrl-c");
    let copied_all = app
        .update_app(|cx| cx.read_from_clipboard().and_then(|c| c.text()))
        .unwrap_or_default();
    assert!(copied_all.contains("First selectable paragraph in Anthos."), "got: {copied_all:?}");
    assert!(copied_all.contains("Second selectable line for Ctrl+A copy."), "got: {copied_all:?}");
}

#[test]
fn rich_text_inline_links_and_grid_layout_work_headlessly() {
    let clicked_href: Arc<std::sync::Mutex<Option<String>>> = Arc::new(std::sync::Mutex::new(None));
    let clicked_cb = clicked_href.clone();

    let mut app = HeadlessApp::run_program(
        size(px(720.0), px(420.0)),
        |_, _| ((), Command::none()),
        |_, _: (), _, _| Command::none(),
        move |_, _, _, _| {
            VStack::new()
                .p(px(16.0))
                .gap(Space::Lg)
                .child(
                    RichText::new(
                        "e2e-rich",
                        vec![
                            InlineSpan::text("Inspect "),
                            InlineSpan::link("the grid guide", "https://anthos.dev/grid"),
                            InlineSpan::text(" or call "),
                            InlineSpan::code("Grid::cols(3)"),
                            InlineSpan::text(" in code."),
                        ],
                    )
                    .selectable(true)
                    .on_link_click({
                        let clicked_cb = clicked_cb.clone();
                        move |href, _, _| {
                            *clicked_cb.lock().unwrap() = Some(href.to_string());
                        }
                    }),
                )
                .child(
                    Grid::cols(3)
                        .gap(Space::Md)
                        .child(
                            GridItem::new().col_span(2).child(
                                Surface::card()
                                    .p(px(12.0))
                                    .child(Text::body("Spanning 2 columns")),
                            ),
                        )
                        .child(
                            GridItem::new().child(
                                Surface::card()
                                    .p(px(12.0))
                                    .child(Text::body("Column 3")),
                            ),
                        ),
                )
                .child(DataTable::with_columns(
                    "e2e-auto-cols",
                    vec![
                        DataTableColumn::new("k", "Key").auto_width(),
                        DataTableColumn::new("v", "Value").auto_width().max_width(px(280.0)),
                    ],
                    vec![vec!["renderer".into(), "wgpu-native".into()]],
                ))
        },
    )
    .expect("boot RichText & Grid test");

    app.expect_text("Spanning 2 columns");
    app.expect_text("Column 3");
    app.expect_text("wgpu-native");

    // Verify 2-column GridItem sits cleanly left of the 3rd column card.
    let left_span = app
        .painted_texts()
        .iter()
        .find(|t| t.text.contains("Spanning 2 columns"))
        .expect("Spanning 2 columns painted");
    let right_col = app
        .painted_texts()
        .iter()
        .find(|t| t.text.contains("Column 3"))
        .expect("Column 3 painted");
    assert!(
        f32::from(right_col.bounds.origin.x) > f32::from(left_span.bounds.origin.x) + 300.0,
        "expected col 3 card to start >300px right of col 1 span (left={}, right={})",
        f32::from(left_span.bounds.origin.x),
        f32::from(right_col.bounds.origin.x)
    );

    // Click inline link inside RichText.
    let rich_span = app
        .painted_texts()
        .iter()
        .find(|t| t.text.contains("the grid guide"))
        .expect("RichText painted");
    let link_pt = point(
        rich_span.bounds.origin.x + px(85.0),
        rich_span.bounds.origin.y + px(8.0),
    );
    app.click(link_pt);
    assert_eq!(
        clicked_href.lock().unwrap().as_deref(),
        Some("https://anthos.dev/grid")
    );
    app.assert_clean_layout();
}

#[test]
fn wave3_trigger_overlays_uncontrolled_slider_icon_source_and_sortable_work() {
    let slider_seen = Arc::new(std::sync::Mutex::new(None::<f32>));
    let slider_cb = slider_seen.clone();
    let reordered = Arc::new(std::sync::Mutex::new(None::<(usize, usize)>));
    let reordered_cb = reordered.clone();
    let custom_svg = IconSource::svg_str(
        "e2e/custom-diamond",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="12 2 22 12 12 22 2 12"/></svg>"#,
    );

    let mut app = HeadlessApp::run_program(
        size(px(720.0), px(480.0)),
        |_, _| ((), Command::none()),
        |_, _: (), _, _| Command::none(),
        move |_, _, _, _| {
            let ic = custom_svg.clone();
            VStack::new()
                .p(px(16.0))
                .gap(Space::Md)
                .child(
                    HStack::new()
                        .gap(Space::Sm)
                        .child(
                            Dialog::new("w3-dlg", "Zero Ceremony Dialog")
                                .description("Opened from .trigger without state plumbing.")
                                .trigger(Button::new("w3-dlg-trig", "Open Dialog").icon(ic.clone())),
                        )
                        .child(IconButton::new("w3-custom-ib", ic, "Custom SVG Icon")),
                )
                .child(
                    Slider::new("w3-slider", 25.0)
                        .min(0.0)
                        .max(100.0)
                        .on_change({
                            let slider_cb = slider_cb.clone();
                            move |v, _, _| {
                                *slider_cb.lock().unwrap() = Some(v);
                            }
                        }),
                )
                .child(
                    Accordion::new("w3-acc").item(
                        AccordionItem::new("w3-acc-1", "Shipping Details")
                            .content(Text::body("Arrives in 2 business days.")),
                    ),
                )
                .child(
                    SortableList::new("w3-sort")
                        .max_height(px(120.0))
                        .item_stride(36.0)
                        .gap(4.0)
                        .items((0..5).map(|i| {
                            div_item(format!("w3-s-{i}"), format!("Sortable Row {i}"))
                        }))
                        .on_reorder({
                            let reordered_cb = reordered_cb.clone();
                            move |from, to, _, _| {
                                *reordered_cb.lock().unwrap() = Some((from, to));
                            }
                        }),
                )
        },
    )
    .expect("boot wave3 ergonomics test");

    // 1. Trigger Dialog without parent state.
    app.click_button("Open Dialog").expect("click Dialog trigger");
    app.expect_text("Zero Ceremony Dialog");
    app.expect_text("Opened from .trigger without state plumbing.");
    app.click_button("Cancel").expect("close triggered Dialog");
    assert!(
        !app.contains_text("Opened from .trigger without state plumbing."),
        "Dialog should close when Cancel is clicked"
    );

    // 2. Toggle Accordion item interactively.
    assert!(!app.contains_text("Arrives in 2 business days."));
    app.click_text("Shipping Details")
        .expect("click AccordionItem trigger");
    app.expect_text("Arrives in 2 business days.");

    // 3. Scrub Slider without .uncontrolled() and ensure callback fires cleanly.
    app.drag(point(px(200.0), px(74.0)), point(px(520.0), px(74.0)));
    assert!(
        slider_seen.lock().unwrap().is_some(),
        "expected Slider::new(id, 25.0).on_change(...) to fire without .uncontrolled()"
    );

    // 4. Drag first SortableList row downward inside scrollable viewport.
    if let Some(first_row) = app.painted_texts().iter().find(|t| t.text == "Sortable Row 0") {
        let start = gpui::point(
            first_row.bounds.origin.x + px(40.0),
            first_row.bounds.origin.y + px(12.0),
        );
        let end = gpui::point(start.x, start.y + px(82.0));
        app.drag(start, end);
    }
    assert!(
        reordered.lock().unwrap().is_some(),
        "expected SortableList with max_height to trigger on_reorder"
    );
    app.assert_clean_layout();
}

fn div_item(_id: impl Into<String>, label: String) -> impl IntoElement {
    Surface::inset()
        .h(px(36.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .child(Text::body_sm(label))
}

#[test]
fn wave4_semantic_accesskit_roles_and_action_dispatch_conform() {
    let slider_val = Arc::new(std::sync::Mutex::new(20.0_f32));
    let number_val = Arc::new(std::sync::Mutex::new(10.0_f64));
    let slider_cb = slider_val.clone();
    let number_cb = number_val.clone();

    let tree_roots = vec![
        anthos_kit::TreeNode::new("root-src", "src")
            .child(anthos_kit::TreeNode::new("root-lib", "lib.rs")),
    ];

    let mut app = HeadlessApp::run_program(
        size(px(1080.0), px(840.0)),
        |_, _| ((), Command::none()),
        |_, _: (), _, _| Command::<()>::none(),
        move |_, _, _, _| {
            let roots = tree_roots.clone();
            let slider_cb = slider_cb.clone();
            let number_cb = number_cb.clone();
            ScrollArea::new("w4-a11y-scroll")
                .size_full()
                .child(
                    VStack::new()
                        .padding(Space::Md)
                        .gap(Space::Md)
                        .child(Heading::h2("Accessibility Audit"))
                        .child(
                            Alert::new()
                                .id("w4-alert")
                                .title("Storage Low")
                                .description("Only 2 GB left on volume."),
                        )
                        .child(
                            Slider::new("w4-slider", 20.0)
                                .min(0.0)
                                .max(100.0)
                                .step(5.0)
                                .aria_label("Master Volume")
                                .on_change(move |v, _, _| {
                                    *slider_cb.lock().unwrap() = v;
                                }),
                        )
                        .child(
                            NumberInput::new("w4-number", 10.0)
                                .min(0.0)
                                .max(50.0)
                                .step(2.0)
                                .on_change(move |v, _, _| {
                                    *number_cb.lock().unwrap() = v;
                                }),
                        )
                        .child(Progress::new(0.65).id("w4-progress"))
                        .child(anthos_kit::Gauge::new(72.0).id("w4-gauge").label("CPU"))
                        .child(
                            anthos_kit::Table::new("w4-table")
                                .headers(["Service", "State"])
                                .row(["anthos-kit", "healthy"]),
                        )
                        .child(
                            DataTable::new(
                                "w4-grid",
                                vec![anthos_kit::DataTableRow {
                                    id: "1".into(),
                                    status: "ok".into(),
                                    email: "ops@anthos.dev".into(),
                                    amount: 10.0,
                                    selected: false,
                                }],
                            )
                            .columns([
                                DataTableColumn::new("status", "Status").auto_width(),
                                DataTableColumn::new("email", "Email").auto_width(),
                            ]),
                        )
                        .child(
                            anthos_kit::Tree::new("w4-tree", roots)
                                .default_expanded(["root-src"])
                                .height(px(100.0)),
                        ),
                )
        },
    )
    .expect("boot wave4 a11y app");

    app.assert_clean_layout();
    let nodes = app.a11y_nodes();

    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Heading),
        "Heading must emit Role::Heading"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Alert),
        "Alert must emit Role::Alert"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::ProgressIndicator),
        "Progress must emit Role::ProgressIndicator"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Meter),
        "Gauge must emit Role::Meter"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Table),
        "Table must emit Role::Table"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::ColumnHeader),
        "Table must emit Role::ColumnHeader"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Row),
        "Table/DataTable must emit Role::Row"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Cell),
        "Table must emit Role::Cell"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Grid),
        "DataTable must emit Role::Grid"
    );
    assert!(
        nodes.iter().any(|n| n.role == gpui::Role::Tree),
        "Tree must emit Role::Tree"
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.role == gpui::Role::TreeItem && n.expanded == Some(true)),
        "Expanded TreeItem must report expanded=Some(true)"
    );

    let slider_node = nodes
        .iter()
        .find(|n| n.role == gpui::Role::Slider)
        .expect("Slider must emit Role::Slider")
        .clone();
    assert_eq!(slider_node.numeric_value, Some(20.0));
    assert_eq!(slider_node.min_numeric_value, Some(0.0));
    assert_eq!(slider_node.max_numeric_value, Some(100.0));

    app.trigger_a11y_action(slider_node.node_id, gpui::AccessibleAction::Increment, None);
    assert_eq!(
        *slider_val.lock().unwrap(),
        25.0,
        "Slider AccessKit Increment must step by step=5.0"
    );

    app.trigger_a11y_action(
        slider_node.node_id,
        gpui::AccessibleAction::SetValue,
        Some(accesskit::ActionData::NumericValue(64.0)),
    );
    assert_eq!(
        *slider_val.lock().unwrap(),
        65.0_f32, // quantized or exact depending on snap; verify changed from 25.0!
    );

    let spin_node = nodes
        .iter()
        .find(|n| n.role == gpui::Role::SpinButton)
        .expect("NumberInput must emit Role::SpinButton")
        .clone();
    assert_eq!(spin_node.numeric_value, Some(10.0));
    app.trigger_a11y_action(spin_node.node_id, gpui::AccessibleAction::Increment, None);
    assert_eq!(
        *number_val.lock().unwrap(),
        12.0,
        "NumberInput AccessKit Increment must step by step=2.0"
    );
}

#[derive(Clone)]
enum PortableTestMsg {
    Typed(String),
    Increment,
}

#[test]
fn portable_session_drives_touch_ime_back_and_display_list_with_cosmic_text() {
    use anthos_kit::portable::{
        MemoryPortableHost, PortableAppSession, PortableTouchPhase, SceneDisplayList, shared_host,
    };

    struct State {
        count: usize,
        typed: String,
    }

    let back_hits = Arc::new(AtomicUsize::new(0));
    let back_hits_boot = back_hits.clone();
    let host = shared_host(MemoryPortableHost::new());

    let mut session = PortableAppSession::run_program(
        390.0,
        844.0,
        3.0,
        anthos_kit::PlatformFlavor::AndroidNative,
        host.clone(),
        move |_, cx| {
            let b = back_hits_boot.clone();
            anthos_kit::set_back_action(
                Arc::new(move |_| {
                    b.fetch_add(1, Ordering::SeqCst);
                    true
                }),
                cx,
            );
            (
                State {
                    count: 0,
                    typed: String::new(),
                },
                Command::none(),
            )
        },
        |state, msg, _, _| {
            match msg {
                PortableTestMsg::Typed(v) => state.typed = v,
                PortableTestMsg::Increment => state.count += 1,
            }
            Command::none()
        },
        |state, scope, _, _| {
            VStack::new()
                .padding(Space::Md)
                .gap(Space::Md)
                .child(Heading::h2(format!(
                    "Count {} Text {}",
                    state.count, state.typed
                )))
                .child(
                    Input::new("p-input")
                        .aria_label("Portable Input")
                        .placeholder("Type via IME")
                        .on_change(scope.bind(PortableTestMsg::Typed)),
                )
                .child(
                    Button::new("p-btn", "Tap Action")
                        .variant(ButtonVariant::Default)
                        .on_click(scope.click(PortableTestMsg::Increment)),
                )
        },
    )
    .expect("boot PortableAppSession with CosmicTextSystem");

    let frame1 = session.step_frame();
    assert!(!frame1.quads.is_empty(), "expected painted quads in SceneDisplayList");
    assert!(
        !frame1.sprites.is_empty(),
        "expected glyph sprites from bundled Geist CosmicTextSystem"
    );
    assert!(
        !frame1.atlas_uploads.is_empty(),
        "expected delta atlas uploads on first portable frame"
    );

    // Verify AKDL v1 binary pack/unpack roundtrip.
    let bin = frame1.encode_binary();
    let decoded = SceneDisplayList::decode_binary(&bin).expect("decode binary SceneDisplayList");
    assert_eq!(decoded.quads.len(), frame1.quads.len());
    assert_eq!(decoded.sprites.len(), frame1.sprites.len());
    assert_eq!(decoded.atlas_uploads.len(), frame1.atlas_uploads.len());

    // Tap the Button via touch events.
    let btn = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::Button && n.display_name().contains("Tap Action"))
        .expect("find portable Tap Action button");
    let btn_pt = btn.center().expect("button center");
    session.dispatch_touch(
        PortableTouchPhase::Began,
        f32::from(btn_pt.x),
        f32::from(btn_pt.y),
    );
    session.dispatch_touch(
        PortableTouchPhase::Ended,
        f32::from(btn_pt.x),
        f32::from(btn_pt.y),
    );
    let frame2 = session.step_frame();
    assert!(
        frame2.atlas_uploads.len() <= frame1.atlas_uploads.len(),
        "delta atlas upload cache should avoid re-uploading every cached tile"
    );

    // Focus Input via touch and inject IME text.
    let inp = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::TextInput)
        .expect("find portable Input node");
    let inp_pt = inp.center().expect("input center");
    session.dispatch_touch(
        PortableTouchPhase::Began,
        f32::from(inp_pt.x),
        f32::from(inp_pt.y),
    );
    session.dispatch_touch(
        PortableTouchPhase::Ended,
        f32::from(inp_pt.x),
        f32::from(inp_pt.y),
    );
    session.step_frame();
    assert!(
        host.ime_visible(),
        "focusing portable Input must ask host to show soft keyboard / IME"
    );
    assert!(session.ime_commit_text("hello"));
    session.step_frame();

    // Update OS insets (virtual keyboard raised) + rasterize RGBA frame.
    session.set_window_insets(
        SafeAreaInsets {
            top: 28.0,
            right: 0.0,
            bottom: 20.0,
            left: 0.0,
        },
        280.0,
    );
    let _frame3 = session.step_frame();
    let (rw, rh, rgba) = session.render_rgba();
    assert_eq!(rw, (390.0 * 3.0) as u32);
    assert_eq!(rh, (844.0 * 3.0) as u32);
    assert_eq!(rgba.len(), (rw * rh * 4) as usize);

    // Dispatch hardware/gesture Back event through GlobalBackHandler.
    assert!(session.navigate_back());
    assert_eq!(back_hits.load(Ordering::SeqCst), 1);
}

#[test]
fn compact_touch_select_and_dropdown_promote_to_bottom_sheet() {
    use anthos_kit::portable::{MemoryPortableHost, PortableAppSession, PortableTouchPhase};

    #[derive(Default)]
    struct OverlayState {
        selected: Option<String>,
        picked_action: String,
    }
    #[derive(Clone)]
    enum OverlayMsg {
        Selected(String),
        Picked(String),
    }

    let host = std::sync::Arc::new(MemoryPortableHost::new());
    let mut session = PortableAppSession::run_program(
        390.0,
        844.0,
        3.0,
        anthos_kit::PlatformFlavor::AndroidNative,
        host,
        |_win, _cx| (OverlayState::default(), Command::none()),
        |state, msg, _win, _cx| {
            match msg {
                OverlayMsg::Selected(v) => state.selected = Some(v),
                OverlayMsg::Picked(v) => state.picked_action = v,
            }
            Command::none()
        },
        |state, scope, _win, _cx| {
            let sel_cb = scope.bind(OverlayMsg::Selected);
            let act_cb = scope.emit(OverlayMsg::Picked("Archived".into()));
            VStack::new()
                .padding(Space::Md)
                .gap(Space::Md)
                .child(
                    Heading::h2(format!(
                        "Selected: {} | Action: {}",
                        state.selected.as_deref().unwrap_or("None"),
                        state.picked_action
                    )),
                )
                .child(
                    Select::new("sheet-select", "Choose target")
                        .option("alpha", "Alpha Target")
                        .option("beta", "Beta Target")
                        .on_change(move |val, win, cx| sel_cb(val.to_string(), win, cx)),
                )
                .child(
                    DropdownMenu::new("sheet-menu")
                        .trigger(Button::new("sheet-menu-btn", "More Actions"))
                        .item(
                            DropdownMenuItem::new("Archive Item")
                                .on_click(move |win, cx| act_cb(win, cx)),
                        ),
                )
        },
    )
    .expect("boot compact touch sheet test");

    session.step_frame();
    assert!(!session.has_active_overlays());

    // Open Select via touch tap -> must promote to ModalPortal bottom sheet (`use_sheet = true`).
    let select_trig = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::ComboBox)
        .expect("find Select trigger");
    let pt = select_trig.center().expect("select center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(pt.x), f32::from(pt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(pt.x), f32::from(pt.y));
    std::thread::sleep(Duration::from_millis(260));
    session.step_frame();
    assert!(
        session.has_active_overlays(),
        "compact touch Select should promote into bottom sheet ModalPortal"
    );

    // Pick "Beta Target" inside the bottom sheet (44dp+ touch row).
    let beta = session
        .a11y_nodes()
        .into_iter()
        .find(|n| {
            n.role == gpui::Role::ListBoxOption
                && n.label.as_deref().is_some_and(|l| l.contains("Beta Target"))
        })
        .expect("find Beta Target option in bottom sheet");
    let bpt = beta.center().expect("beta center");
    let beta_h = beta.bounds.expect("beta bounds").size.height;
    assert!(
        f32::from(beta_h) >= 43.0,
        "touch sheet rows must meet >=44dp target height, got {:?}",
        beta_h
    );
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(bpt.x), f32::from(bpt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(bpt.x), f32::from(bpt.y));
    session.step_frame();
    session.step_frame();

    let summary = session
        .a11y_nodes()
        .into_iter()
        .any(|n| n.label.as_deref().is_some_and(|l| l.contains("Selected: beta")));
    assert!(summary, "expected Select choice 'beta' from bottom sheet");

    // Open DropdownMenu via touch tap -> must promote to ModalPortal bottom sheet too.
    let menu_btn = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::Button && n.label.as_deref() == Some("More Actions"))
        .expect("find More Actions button");
    let mpt = menu_btn.center().expect("menu btn center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(mpt.x), f32::from(mpt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(mpt.x), f32::from(mpt.y));
    std::thread::sleep(Duration::from_millis(260));
    session.step_frame();

    let arch = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::MenuItem && n.label.as_deref() == Some("Archive Item"))
        .expect("find Archive Item inside bottom sheet");
    let arch_h = arch.bounds.expect("arch bounds").size.height;
    assert!(f32::from(arch_h) >= 43.0);
    let apt = arch.center().expect("archive center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(apt.x), f32::from(apt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(apt.x), f32::from(apt.y));
    session.step_frame();
    session.step_frame();

    let has_archived = session
        .a11y_nodes()
        .into_iter()
        .any(|n| n.label.as_deref().is_some_and(|l| l.contains("Action: Archived")));
    assert!(has_archived, "expected DropdownMenu action fired from bottom sheet");
}

#[cfg(feature = "m3")]
#[test]
fn m3_phone_first_suite_adapts_badges_drawer_nav_stack_and_action_sheet() {
    use anthos_kit::m3::{
        M3ActionItem, M3ActionSheet, M3Chip, M3ChipKind, M3ExtendedFab, M3ListItem,
        M3NavDestination, M3NavStack, M3NavigationSuiteScaffold, M3Screen, M3SegmentedButton,
        M3TopAppBar, M3TopAppBarVariant,
    };
    use anthos_kit::portable::{MemoryPortableHost, PortableAppSession, PortableTouchPhase};

    #[derive(Default)]
    struct M3Demo {
        tab: usize,
        drawer_open: bool,
        pushed: bool,
        segment: usize,
        filter_unread: bool,
        last_action: String,
    }
    #[derive(Clone)]
    enum Msg {
        SelectTab(usize),
        SetDrawer(bool),
        PushDetail(bool),
        SelectSegment(usize),
        ToggleUnread,
        Action(&'static str),
    }

    const DESTS: &[M3NavDestination] = &[
        M3NavDestination {
            id: "feed",
            label: "Feed",
            icon: Lucide::Inbox,
            badge: Some("3"),
        },
        M3NavDestination {
            id: "catalog",
            label: "Catalog",
            icon: Lucide::Layers,
            badge: None,
        },
    ];

    let host = std::sync::Arc::new(MemoryPortableHost::new());
    let mut session = PortableAppSession::run_program(
        390.0,
        844.0,
        3.0,
        anthos_kit::PlatformFlavor::AndroidNative,
        host,
        |_win, _cx| (M3Demo::default(), Command::none()),
        |st, msg, _win, _cx| {
            match msg {
                Msg::SelectTab(i) => st.tab = i,
                Msg::SetDrawer(o) => st.drawer_open = o,
                Msg::PushDetail(p) => st.pushed = p,
                Msg::SelectSegment(s) => st.segment = s,
                Msg::ToggleUnread => st.filter_unread = !st.filter_unread,
                Msg::Action(a) => st.last_action = a.to_string(),
            }
            Command::none()
        },
        |st, scope, _win, _cx| {
            let push_open = scope.emit(Msg::PushDetail(true));
            let pop_screen = scope.emit(Msg::PushDetail(false));
            let seg_cb = scope.bind(Msg::SelectSegment);
            let unread_cb = scope.emit(Msg::ToggleUnread);
            let act_cb = scope.emit(Msg::Action("Shared"));

            let root = VStack::new()
                .child(
                    M3TopAppBar::new("m3-test-bar", "Inbox")
                        .variant(M3TopAppBarVariant::Small)
                        .leading(Lucide::Menu, scope.emit(Msg::SetDrawer(true))),
                )
                .child(
                    HStack::new().padding(Space::Sm).gap(Space::Sm).child(
                        M3Chip::new("m3-unread-chip", "Unread")
                            .kind(M3ChipKind::Filter)
                            .selected(st.filter_unread)
                            .on_click(move |w, cx| unread_cb(w, cx)),
                    ),
                )
                .child(
                    M3SegmentedButton::new("m3-seg")
                        .option("Day")
                        .option("Week")
                        .selected_index(st.segment)
                        .on_select(move |idx, w, cx| seg_cb(idx, w, cx)),
                )
                .child(
                    M3ListItem::new("m3-thread-row", "Android 16KB Thread")
                        .supporting_text(format!(
                            "Seg={} Unread={} Act={}",
                            st.segment, st.filter_unread, st.last_action
                        ))
                        .on_click(move |w, cx| push_open(w, cx)),
                )
                .child(
                    M3ActionSheet::new("m3-sheet")
                        .title("Actions")
                        .trigger(Button::new("m3-open-sheet", "Sheet Actions"))
                        .item(M3ActionItem::new(Lucide::Share2, "Share Thread", move |w, cx| {
                            act_cb(w, cx)
                        })),
                );

            let pushed_screen = st.pushed.then(|| {
                M3Screen::new(
                    "thread-detail",
                    "Thread Detail",
                    Heading::h2("Detail Body Active"),
                )
            });

            M3NavigationSuiteScaffold::new("m3-test-scaffold")
                .destinations(DESTS)
                .active_index(st.tab)
                .drawer_open(st.drawer_open)
                .drawer_header("Anthos Mobile")
                .fab(M3ExtendedFab::new("m3-fab", Lucide::Plus, "Compose"))
                .child(
                    M3NavStack::new("m3-nav-stack")
                        .root(root)
                        .pushed(pushed_screen)
                        .on_pop(move |w, cx| pop_screen(w, cx)),
                )
                .on_select(scope.bind(Msg::SelectTab))
                .on_drawer_change(scope.bind(Msg::SetDrawer))
        },
    )
    .expect("boot m3 suite test");

    session.step_frame();
    // 1. Tap Feed row to push M3Screen onto M3NavStack.
    let row = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::Button && n.label.as_deref() == Some("Android 16KB Thread"))
        .expect("find M3ListItem row");
    let rpt = row.center().expect("row center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(rpt.x), f32::from(rpt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(rpt.x), f32::from(rpt.y));
    for _ in 0..14 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        session.step_frame();
    }
    assert!(
        session
            .a11y_nodes()
            .iter()
            .any(|n| n.label.as_deref() == Some("Detail Body Active")),
        "expected pushed M3Screen inside M3NavStack"
    );

    // 2. Tap Back arrow in pushed M3Screen M3TopAppBar -> pop back to root.
    let back_btn = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::Button && n.label.as_deref() == Some("Action"))
        .or_else(|| {
            session.a11y_nodes().into_iter().find(|n| {
                n.role == gpui::Role::Button
                    && n.bounds.is_some_and(|b| f32::from(b.origin.x) < 72.0 && f32::from(b.origin.y) < 72.0)
            })
        })
        .expect("find M3TopAppBar back button");
    let bpt = back_btn.center().expect("back center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(bpt.x), f32::from(bpt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(bpt.x), f32::from(bpt.y));
    session.step_frame();
    session.step_frame();
    assert!(
        !session
            .a11y_nodes()
            .iter()
            .any(|n| n.label.as_deref() == Some("Detail Body Active")),
        "expected M3Screen popped back to root"
    );

    // 3. Resize to 720x900 Medium width and confirm clean layout + M3ActionSheet modal trigger.
    session.resize(720.0, 900.0, 2.0);
    session.step_frame();
    let open_sheet = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::Button && n.label.as_deref() == Some("Sheet Actions"))
        .expect("find Sheet Actions trigger");
    let spt = open_sheet.center().expect("sheet trigger center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(spt.x), f32::from(spt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(spt.x), f32::from(spt.y));
    std::thread::sleep(Duration::from_millis(260));
    session.step_frame();
    assert!(session.has_active_overlays(), "M3ActionSheet should open modal portal");
}

#[cfg(feature = "m3")]
#[test]
fn portable_pill_clip_touch_slider_and_midscreen_swipe_drawer_work() {
    use anthos_kit::m3::{
        M3NavDestination, M3NavigationSuiteScaffold, M3SegmentedButton, M3SwipeRow, M3TopAppBar,
    };
    use anthos_kit::portable::{
        MemoryPortableHost, PortableAppSession, PortableTouchPhase, SceneDisplayList,
    };

    #[derive(Default)]
    struct NavModel {
        drawer_open: bool,
    }
    struct MobileState {
        nav: gpui::Entity<NavModel>,
        seg: usize,
        slider: f32,
    }
    #[derive(Clone)]
    enum MobileMsg {
        SetDrawer(bool),
        SetSeg(usize),
        SetSlider(f32),
        Archived,
    }

    const DESTS: &[M3NavDestination] = &[
        M3NavDestination {
            id: "feed",
            label: "Feed",
            icon: Lucide::Inbox,
            badge: Some("2"),
        },
        M3NavDestination {
            id: "cat",
            label: "Catalog",
            icon: Lucide::Layers,
            badge: None,
        },
    ];

    let archived_flag = Arc::new(AtomicBool::new(false));
    let archived_cb = archived_flag.clone();
    let host = std::sync::Arc::new(MemoryPortableHost::new());
    let mut session = PortableAppSession::run_program(
        390.0,
        844.0,
        2.0,
        anthos_kit::PlatformFlavor::AndroidNative,
        host.clone(),
        |_win, cx| {
            let nav = cx.new(|_| NavModel::default());
            let nav_chk = nav.clone();
            let nav_act = nav.clone();
            anthos_kit::set_back_handler(
                std::sync::Arc::new(move |cx| nav_chk.read(cx).drawer_open),
                std::sync::Arc::new(move |cx| {
                    let closed = nav_act.update(cx, |m, cx| {
                        if m.drawer_open {
                            m.drawer_open = false;
                            cx.notify();
                            true
                        } else {
                            false
                        }
                    });
                    closed
                }),
                cx,
            );
            (
                MobileState {
                    nav,
                    seg: 0,
                    slider: 50.0,
                },
                Command::none(),
            )
        },
        move |st, msg, _win, cx| {
            match msg {
                MobileMsg::SetDrawer(o) => {
                    st.nav.update(cx, |m, cx| {
                        m.drawer_open = o;
                        cx.notify();
                    });
                }
                MobileMsg::SetSeg(i) => st.seg = i,
                MobileMsg::SetSlider(v) => st.slider = v,
                MobileMsg::Archived => {
                    archived_cb.store(true, Ordering::SeqCst);
                }
            }
            Command::none()
        },
        |st, scope, _win, cx| {
            let open = st.nav.read(cx).drawer_open;
            let seg_cb = scope.bind(MobileMsg::SetSeg);
            let sl_cb = scope.bind(MobileMsg::SetSlider);
            let arch_cb = scope.emit(MobileMsg::Archived);

            let body = VStack::new()
                .w_full()
                .gap(Space::Md)
                .child(M3TopAppBar::new("t-bar", "Mobile QA"))
                .child(
                    VStack::new()
                        .padding(Space::Md)
                        .gap(Space::Md)
                        .child(
                            M3SegmentedButton::new("t-seg")
                                .option("Day")
                                .option("Week")
                                .selected_index(st.seg)
                                .on_select(move |i, w, cx| seg_cb(i, w, cx)),
                        )
                        .child(
                            Slider::new("t-slider", st.slider)
                                .min(0.0)
                                .max(100.0)
                                .on_change(move |v, w, cx| sl_cb(v, w, cx)),
                        )
                        .child(
                            M3SwipeRow::new("t-swipe-row")
                                .end_action("Archive", move |w, cx| arch_cb(w, cx))
                                .child(
                                    VStack::new()
                                        .padding(Space::Md)
                                        .child(Text::body("Swipe right to open drawer")),
                                ),
                        ),
                );

            M3NavigationSuiteScaffold::new("t-scaffold")
                .destinations(DESTS)
                .active_index(0)
                .drawer_open(open)
                .drawer_header("Workspace")
                .child(body)
                .on_drawer_change(scope.bind(MobileMsg::SetDrawer))
        },
    )
    .expect("boot mobile QA session");

    session.set_window_insets(
        SafeAreaInsets {
            top: 32.0,
            right: 0.0,
            bottom: 24.0,
            left: 0.0,
        },
        0.0,
    );
    let dl = session.step_frame();
    assert!(!session.can_handle_back(), "at root, can_handle_back must be false");
    assert_eq!(host.back_enabled(), Some(false));

    // Verify AKDL v2 encodes rounded clips (M3SegmentedButton outer pill).
    let roundtrip = SceneDisplayList::decode_binary(&dl.encode_binary()).expect("decode AKDL v2");
    assert!(
        roundtrip.quads.iter().any(|q| q.rounded_clip.is_some()),
        "expected overflow_hidden rounded_full segments to export rounded_clip in AKDL v2"
    );

    // Verify single-applied SafeAreaInsets (TopAppBar quad starts at y == 0 with height == 32 + 56 = 88dp, Slider >= 44dp).
    let slider_node = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::Slider)
        .expect("find Slider node");
    let slider_h = f32::from(slider_node.bounds.expect("slider bounds").size.height);
    assert!(
        slider_h >= 43.0,
        "MobileTouch Slider height should be >= 44dp, got {slider_h}"
    );
    let has_single_top_bar = dl.quads.iter().any(|q| {
        q.bounds[1].abs() < 2.0
            && (q.bounds[2] - 780.0).abs() < 4.0
            && (q.bounds[3] - 176.0).abs() < 6.0
    });
    assert!(
        has_single_top_bar,
        "TopAppBar quad must have height ~88dp (32dp safe_area + 56dp bar) anchored at y=0, not double-padded"
    );

    // Mid-screen swipe-right from x=120 -> x=290 (NOT from bezel!) opens the drawer!
    assert!(!session.dispatch_touch(PortableTouchPhase::Began, 120.0, 420.0));
    assert!(
        session.dispatch_touch(PortableTouchPhase::Moved, 148.0, 420.0),
        "horizontal swipe-right across mid-screen must claim pointer capture for M3 drawer"
    );
    let _ = session.step_frame();
    session.dispatch_touch(PortableTouchPhase::Moved, 290.0, 420.0);
    let mid_dl = session.step_frame();
    assert!(
        mid_dl.quads.iter().any(|q| q.bounds[2] > 500.0 && q.bounds[0] < 0.0),
        "drawer panel must translate smoothly via TranslateLayer with negative X during mid-drag"
    );
    session.dispatch_touch(PortableTouchPhase::Ended, 290.0, 420.0);
    for _ in 0..8 {
        let _ = session.step_frame();
    }
    assert!(session.can_handle_back(), "open drawer must enable hardware Back interception");
    assert_eq!(host.back_enabled(), Some(true));

    // Swipe-left directly over the open `.occlude()` drawer panel (directly over `t-swipe-row`!)
    // closes the drawer without triggering the occluded `M3SwipeRow` underneath.
    let swipe_y = f32::from(slider_node.bounds.expect("slider bounds").bottom()) + 36.0;
    assert!(!session.dispatch_touch(PortableTouchPhase::Began, 220.0, swipe_y));
    assert!(
        session.dispatch_touch(PortableTouchPhase::Moved, 180.0, swipe_y),
        "horizontal swipe-left directly over open `.occlude()` drawer panel must claim pointer capture"
    );
    session.dispatch_touch(PortableTouchPhase::Moved, 40.0, swipe_y);
    session.dispatch_touch(PortableTouchPhase::Ended, 40.0, swipe_y);
    for _ in 0..16 {
        let _ = session.step_frame();
    }
    assert!(!session.can_handle_back(), "swiping left on open drawer must close it");
    assert_eq!(host.back_enabled(), Some(false));
    assert!(
        !archived_flag.load(Ordering::SeqCst),
        "occluded M3SwipeRow underneath open drawer must NOT intercept swipe-left"
    );

    // Re-open via mid-screen swipe-right, then test hardware Back interception.
    assert!(!session.dispatch_touch(PortableTouchPhase::Began, 120.0, 420.0));
    assert!(session.dispatch_touch(PortableTouchPhase::Moved, 160.0, 420.0));
    session.dispatch_touch(PortableTouchPhase::Moved, 290.0, 420.0);
    session.dispatch_touch(PortableTouchPhase::Ended, 290.0, 420.0);
    for _ in 0..8 {
        let _ = session.step_frame();
    }
    assert!(session.can_handle_back());
    assert!(session.navigate_back(), "navigate_back must close open drawer");
    for _ in 0..16 {
        let _ = session.step_frame();
    }
    assert!(!session.can_handle_back(), "closing drawer via Back must return can_handle_back to false");
    assert_eq!(host.back_enabled(), Some(false));

    // M3SwipeRow horizontal swipe-left claims pointer capture and triggers archive without opening drawer.
    assert!(!session.dispatch_touch(PortableTouchPhase::Began, 280.0, swipe_y));
    assert!(
        session.dispatch_touch(PortableTouchPhase::Moved, 240.0, swipe_y),
        "M3SwipeRow end-action swipe-left must claim pointer capture"
    );
    session.dispatch_touch(PortableTouchPhase::Moved, 140.0, swipe_y);
    session.dispatch_touch(PortableTouchPhase::Ended, 140.0, swipe_y);
    let _ = session.step_frame();
    assert!(archived_flag.load(Ordering::SeqCst), "expected M3SwipeRow swipe-left to trigger end_action");
    assert!(!session.can_handle_back(), "M3SwipeRow archive must not open drawer");
}

#[cfg(feature = "text")]
#[test]
fn portable_wave1_ime_clipboard_storage_pinch_and_long_press_work() {
    use anthos_kit::portable::{
        HostEventDto, MemoryPortableHost, PortableAppSession, PortableTouchPhase,
        QueuedPortableHost,
    };

    let tmp_root = std::env::temp_dir().join(format!("anthos_w1_root_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    anthos_kit::set_default_storage_root(&tmp_root);
    let store = anthos_kit::AppStorage::new("wave1-demo");
    store.set("theme", &"rose".to_string()).expect("save under override root");
    assert!(tmp_root.join("wave1-demo").join("theme.json").exists());
    anthos_kit::set_default_storage_root("");
    let _ = std::fs::remove_dir_all(&tmp_root);

    let host = std::sync::Arc::new(QueuedPortableHost::default());
    host.set_clipboard("from-chrome-clip");

    let mut session = PortableAppSession::run_program(
        390.0,
        844.0,
        2.0,
        anthos_kit::PlatformFlavor::AndroidNative,
        host.clone(),
        |_win, cx| {
            let input = cx.new(|cx| anthos_kit::InputState::new(cx));
            (input, Command::none())
        },
        |_input, _: (), _win, _cx| Command::none(),
        |input, _scope, _win, cx| {
            let telemetry = anthos_kit::touch_gesture_telemetry(cx);
            VStack::new()
                .padding(Space::Md)
                .gap(Space::Md)
                .child(anthos_kit::Input::new("w1-input").state(input).placeholder("Type here..."))
                .child(Button::new(
                    "w1-telemetry-btn",
                    format!(
                        "pinch:{:.2}:lp:{}",
                        telemetry.pinch_scale, telemetry.long_press_count
                    ),
                ))
        },
    )
    .expect("boot wave1 session");
    let _ = session.step_frame();

    // Tap Input to focus & test stateful UTF-16 IME + deleteSurroundingText + finishComposing + paste.
    let input_node = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::TextInput)
        .expect("find TextInput");
    let pt = input_node.center().expect("input center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(pt.x), f32::from(pt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(pt.x), f32::from(pt.y));
    let _ = session.step_frame();

    assert!(session.ime_commit_text("Hello world"));
    assert!(session.ime_set_composing_text("!"));
    let snap1 = session.ime_snapshot();
    assert!(snap1.focused);
    assert_eq!(snap1.text, "Hello world!");
    assert_eq!(snap1.comp_end, 12);

    assert!(session.ime_finish_composing());
    assert!(session.ime_delete_surrounding(6, 0));
    let snap2 = session.ime_snapshot();
    assert_eq!(snap2.text, "Hello ");

    session.dispatch_key("ctrl-v");
    let snap3 = session.ime_snapshot();
    assert_eq!(snap3.text, "Hello from-chrome-clip");

    // Long press on focused input requests floating selection menu & updates telemetry.
    assert!(session.dispatch_long_press(f32::from(pt.x), f32::from(pt.y)));
    let events_json = host.drain_json();
    assert!(
        events_json.contains("\"kind\":\"selection_menu\""),
        "expected SelectionMenu event on input long-press, got: {events_json}"
    );
    let _ = HostEventDto::RequestFrame;
    let _ = MemoryPortableHost::new();

    // Pinch dispatch updates global pinch telemetry cleanly.
    session.dispatch_pinch(195.0, 320.0, 0.5);
    let _ = session.step_frame();
    assert!(
        session
            .a11y_nodes()
            .iter()
            .any(|n| n.label.as_deref().is_some_and(|l| l.contains("pinch:1.50:lp:1"))),
        "expected updated pinch & long-press telemetry in frame"
    );
}

#[cfg(feature = "charts")]
#[test]
fn portable_wave2_akdl_v3_bezier_charts_gradients_and_rounded_sprites_work() {
    use anthos_kit::charts::{ChartSeries, LineChart, PieChart, PieSlice};
    use anthos_kit::portable::{
        DisplayAtlasKind, DisplayPathOp, PortableAppSession, QueuedPortableHost, SceneDisplayList,
    };

    let mut pm = tiny_skia::Pixmap::new(8, 8).expect("alloc 8x8 test pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(56, 189, 248, 255));
    let png_bytes = pm.encode_png().expect("encode test png");

    let host = std::sync::Arc::new(QueuedPortableHost::default());
    let mut session = PortableAppSession::run_program(
        390.0,
        844.0,
        2.0,
        anthos_kit::PlatformFlavor::AndroidNative,
        host,
        |_win, _cx| (png_bytes, Command::none()),
        |_state, _: (), _win, _cx| Command::none(),
        |png, _scope, _win, _cx| {
            VStack::new()
                .padding(Space::Md)
                .gap(Space::Md)
                .child(
                    Scrim::top("w2-scrim")
                        .child(Text::body("Gradient Scrim")),
                )
                .child(
                    Avatar::new("AK")
                        .id("w2-avatar")
                        .with_control_size(ControlSize::Lg)
                        .image_bytes(gpui::ImageFormat::Png, png.clone()),
                )
                .child(
                    LineChart::new(
                        "w2-line",
                        vec!["Q1", "Q2", "Q3", "Q4"],
                        vec![ChartSeries::new("RPS", vec![18.0, 62.0, 41.0, 95.0], 0)],
                    )
                    .height(140.0),
                )
                .child(
                    PieChart::new(
                        "w2-pie",
                        vec![
                            PieSlice::new("Skia", 60.0, 0),
                            PieSlice::new("WGPU", 40.0, 1),
                        ],
                    )
                    .diameter(140.0)
                    .donut(0.55),
                )
        },
    )
    .expect("boot wave2 session");

    let dl = session.step_frame();
    let encoded = dl.encode_binary();
    let decoded = SceneDisplayList::decode_binary(&encoded).expect("decode AKDL v3");

    assert!(
        decoded.quads.iter().any(|q| q.gradient.is_some()),
        "expected LinearGradient quad from Scrim"
    );
    assert!(
        decoded.polygons.iter().any(|p| p.ops.iter().any(|op| matches!(op, DisplayPathOp::QuadTo(_)))),
        "expected true QuadTo Bezier curve ops from LineChart/PieChart"
    );
    assert!(
        decoded.sprites.iter().any(|sp| {
            sp.kind == DisplayAtlasKind::Polychrome
                && sp.corner_radii.iter().any(|&r| r > 4.0)
        }),
        "expected PolychromeSprite with rounded corner_radii from Avatar"
    );

    let (rw, rh, rgba) = session.render_rgba();
    assert!(rw >= 780 && rh >= 1688);
    assert!(
        rgba.chunks_exact(4).any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20),
        "expected non-empty rasterized RGBA scene"
    );
}

#[cfg(all(feature = "m3", feature = "text"))]
#[test]
fn portable_wave3_m3_virtual_list_text_field_pickers_and_gestures_work() {
    use anthos_kit::m3::{
        M3BottomSheet, M3DatePickerSheet, M3NavStack, M3PullToRefresh, M3Screen, M3SwipePager,
        M3TabRow, M3TextField, M3TextFieldVariant, M3TimePickerSheet, M3TopAppBar,
        M3TopAppBarVariant, M3VirtualList, SimpleDate, SimpleTime,
    };
    use anthos_kit::portable::{PortableAppSession, PortableTouchPhase, QueuedPortableHost};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct Wave3M3State {
        input: gpui::Entity<anthos_kit::InputState>,
        list_handle: gpui::UniformListScrollHandle,
        scroll_handle: gpui::ScrollHandle,
        rendered_rows: Arc<AtomicUsize>,
        saw_row_500: Arc<AtomicBool>,
        date_open: bool,
        time_open: bool,
        sheet_open: bool,
        pushed_open: bool,
        page_index: usize,
        picked_date: SimpleDate,
        picked_time: SimpleTime,
    }

    #[derive(Clone)]
    enum Wave3Msg {
        SetDateOpen(bool),
        PickedDate(SimpleDate),
        SetTimeOpen(bool),
        PickedTime(SimpleTime),
        SetSheetOpen(bool),
        PushScreen,
        PopScreen,
        SetPage(usize),
    }

    let rendered_rows = Arc::new(AtomicUsize::new(0));
    let saw_row_500 = Arc::new(AtomicBool::new(false));
    let rendered_rows_boot = rendered_rows.clone();
    let saw_500_boot = saw_row_500.clone();

    let host = Arc::new(QueuedPortableHost::default());
    let mut session = PortableAppSession::run_program(
        390.0,
        844.0,
        2.0,
        anthos_kit::PlatformFlavor::AndroidNative,
        host,
        move |_win, cx| {
            let input = cx.new(anthos_kit::InputState::new);
            let list_handle = gpui::UniformListScrollHandle::new();
            list_handle.scroll_to_item(0, gpui::ScrollStrategy::Top);
            (
                Wave3M3State {
                    input,
                    list_handle,
                    scroll_handle: gpui::ScrollHandle::new(),
                    rendered_rows: rendered_rows_boot,
                    saw_row_500: saw_500_boot,
                    date_open: false,
                    time_open: false,
                    sheet_open: false,
                    pushed_open: false,
                    page_index: 0,
                    picked_date: SimpleDate::new(2026, 11, 1),
                    picked_time: SimpleTime::new(9, 30),
                },
                Command::none(),
            )
        },
        |st, msg, _win, _cx| {
            match msg {
                Wave3Msg::SetDateOpen(v) => st.date_open = v,
                Wave3Msg::PickedDate(d) => st.picked_date = d,
                Wave3Msg::SetTimeOpen(v) => st.time_open = v,
                Wave3Msg::PickedTime(t) => st.picked_time = t,
                Wave3Msg::SetSheetOpen(v) => st.sheet_open = v,
                Wave3Msg::PushScreen => st.pushed_open = true,
                Wave3Msg::PopScreen => st.pushed_open = false,
                Wave3Msg::SetPage(p) => st.page_index = p,
            }
            Command::none()
        },
        |st, scope, _win, _cx| {
            let rr = st.rendered_rows.clone();
            let s500 = st.saw_row_500.clone();
            let vlist = M3VirtualList::new("w3-vlist", 10_000, 48.0, move |idx, _, _| {
                rr.fetch_add(1, Ordering::SeqCst);
                if idx == 500 {
                    s500.store(true, Ordering::SeqCst);
                }
                Button::new(("vrow", idx), format!("Row #{idx}")).into_any_element()
            })
            .height(px(220.0))
            .track_scroll(&st.list_handle);

            let date_btn = Button::new("open-date", "Open Date")
                .on_click(scope.click(Wave3Msg::SetDateOpen(true)));
            let time_btn = Button::new("open-time", "Open Time")
                .on_click(scope.click(Wave3Msg::SetTimeOpen(true)));
            let sheet_btn = Button::new("open-sheet", "Open Sheet")
                .on_click(scope.click(Wave3Msg::SetSheetOpen(true)));
            let push_btn = Button::new("push-screen", "Push Detail")
                .on_click(scope.click(Wave3Msg::PushScreen));

            let pager = M3SwipePager::new("w3-pager", st.page_index, 3)
                .on_page_change(scope.bind(Wave3Msg::SetPage))
                .page(
                    VStack::new()
                        .gap(Space::Sm)
                        .child(
                            M3TextField::new("w3-tf-filled", "Project")
                                .state(&st.input)
                                .max_length(32)
                                .helper_text("Enter name"),
                        )
                        .child(
                            M3TextField::new("w3-tf-outlined", "Status")
                                .variant(M3TextFieldVariant::Outlined)
                                .value("Ok")
                                .error(Some("Check".into())),
                        )
                        .child(HStack::new().gap(Space::Sm).child(date_btn).child(time_btn))
                        .child(HStack::new().gap(Space::Sm).child(sheet_btn).child(push_btn))
                        .child(Button::new("picked-summary", format!("{}|{}", st.picked_date.day, st.picked_time.formatted())))
                        .child(vlist),
                )
                .page(Button::new("page-1-marker", "Studio Panel 1"))
                .page(Button::new("page-2-marker", "Studio Panel 2"));

            let root = M3PullToRefresh::new("w3-ptr", false)
                .scroll_handle(st.scroll_handle.clone())
                .child(
                    VStack::new()
                        .size_full()
                        .child(
                            M3TopAppBar::new("w3-top", "Handbook")
                                .variant(M3TopAppBarVariant::Large)
                                .scroll_handle(st.scroll_handle.clone()),
                        )
                        .child(
                            M3TabRow::new("w3-tabs")
                                .scrollable(true)
                                .tab("Catalog")
                                .tab("Telemetry")
                                .tab("Config")
                                .active_index(st.page_index)
                                .on_select(scope.bind(Wave3Msg::SetPage)),
                        )
                        .child(pager),
                );

            let pushed = st.pushed_open.then(|| {
                M3Screen::new("w3-detail", "Detail", Button::new("detail-marker", "Inside Detail"))
            });

            gpui::div()
                .id("w3-root")
                .relative()
                .size_full()
                .child(
                    M3NavStack::new("w3-nav")
                        .root(root)
                        .pushed(pushed)
                        .on_pop(scope.emit(Wave3Msg::PopScreen)),
                )
                .child(
                    M3DatePickerSheet::new("w3-date", st.date_open, st.picked_date)
                        .on_open_change(scope.bind(Wave3Msg::SetDateOpen))
                        .on_confirm(scope.bind(Wave3Msg::PickedDate)),
                )
                .child(
                    M3TimePickerSheet::new("w3-time", st.time_open, st.picked_time)
                        .on_open_change(scope.bind(Wave3Msg::SetTimeOpen))
                        .on_confirm(scope.bind(Wave3Msg::PickedTime)),
                )
                .child(
                    M3BottomSheet::new("w3-sheet")
                        .open(st.sheet_open)
                        .title("Spring Sheet")
                        .on_open_change(scope.bind(Wave3Msg::SetSheetOpen))
                        .child(Text::body("Drag handle down to dismiss")),
                )
        },
    )
    .expect("boot wave3 m3 session");

    let step_settle = |s: &mut anthos_kit::portable::PortableAppSession| {
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(25));
            let _ = s.step_frame();
        }
    };

    let _ = session.step_frame();
    let initial_rows = rendered_rows.load(Ordering::SeqCst);
    assert!(
        initial_rows > 0 && initial_rows <= 25,
        "M3VirtualList(10_000) mounted unexpected row count: {initial_rows}"
    );

    // Focus M3TextField & test Gboard IME commit.
    let tf = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.role == gpui::Role::TextInput)
        .expect("M3TextField TextInput");
    let c = tf.center().expect("tf center");
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(c.x), f32::from(c.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(c.x), f32::from(c.y));
    let _ = session.step_frame();
    assert!(session.ime_commit_text("Anthos M3"));
    assert_eq!(session.ime_snapshot().text, "Anthos M3");

    // Open DatePicker -> let SpringPhysics::sheet settle -> pick day 15 -> OK.
    let open_date = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("Open Date"))
        .unwrap();
    let p = open_date.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(p.x), f32::from(p.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(p.x), f32::from(p.y));
    step_settle(&mut session);

    let day15 = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref().is_some_and(|l| l.contains("15, 2026")))
        .expect("day 15 pill");
    let p15 = day15.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(p15.x), f32::from(p15.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(p15.x), f32::from(p15.y));
    let _ = session.step_frame();

    let ok_btn = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("Confirm"))
        .expect("Confirm date");
    let pok = ok_btn.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(pok.x), f32::from(pok.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(pok.x), f32::from(pok.y));
    step_settle(&mut session);
    assert!(session.a11y_nodes().iter().any(|n| n.label.as_deref().is_some_and(|l| l.starts_with("15|"))));

    // Open TimePicker -> settle -> tap PM -> OK.
    let open_time = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("Open Time"))
        .unwrap();
    let pt = open_time.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(pt.x), f32::from(pt.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(pt.x), f32::from(pt.y));
    step_settle(&mut session);

    let pm_btn = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("PM"))
        .expect("PM button");
    let ppm = pm_btn.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(ppm.x), f32::from(ppm.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(ppm.x), f32::from(ppm.y));
    let _ = session.step_frame();

    let ok_time = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("Confirm"))
        .expect("Confirm time");
    let pot = ok_time.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(pot.x), f32::from(pot.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(pot.x), f32::from(pot.y));
    step_settle(&mut session);
    assert!(session.a11y_nodes().iter().any(|n| n.label.as_deref().is_some_and(|l| l.ends_with("PM"))));

    // Open BottomSheet -> settle -> drag handle down (>68dp) to dismiss cleanly via spring physics.
    let open_sheet = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("Open Sheet"))
        .unwrap();
    let ps = open_sheet.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(ps.x), f32::from(ps.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(ps.x), f32::from(ps.y));
    step_settle(&mut session);
    assert!(session.has_active_overlays(), "BottomSheet should be open");

    // Drag handle at top edge of Spring Sheet dialog downward (>68dp) to dismiss cleanly.
    let sheet_dialog = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("Spring Sheet"))
        .expect("Spring Sheet dialog bounds");
    let sb = sheet_dialog.bounds.expect("sheet dialog bounds");
    let hx = f32::from(sb.origin.x) + f32::from(sb.size.width) * 0.5;
    let hy = f32::from(sb.origin.y) + 12.0;
    session.dispatch_touch(PortableTouchPhase::Began, hx, hy);
    session.dispatch_touch(PortableTouchPhase::Moved, hx, hy + 45.0);
    session.dispatch_touch(PortableTouchPhase::Moved, hx, hy + 95.0);
    session.dispatch_touch(PortableTouchPhase::Ended, hx, hy + 95.0);
    step_settle(&mut session);
    assert!(!session.has_active_overlays(), "BottomSheet drag-dismiss should close sheet");

    // Push M3NavStack detail screen -> settle -> verify Inside Detail -> swipe right to pop.
    let push_btn_node = session
        .a11y_nodes()
        .into_iter()
        .find(|n| n.label.as_deref() == Some("Push Detail"))
        .expect("Push Detail button");
    let pp = push_btn_node.center().unwrap();
    session.dispatch_touch(PortableTouchPhase::Began, f32::from(pp.x), f32::from(pp.y));
    session.dispatch_touch(PortableTouchPhase::Ended, f32::from(pp.x), f32::from(pp.y));
    step_settle(&mut session);
    assert!(session.a11y_nodes().iter().any(|n| n.label.as_deref() == Some("Inside Detail")));

    session.dispatch_touch(PortableTouchPhase::Began, 36.0, 420.0);
    session.dispatch_touch(PortableTouchPhase::Moved, 130.0, 422.0);
    session.dispatch_touch(PortableTouchPhase::Moved, 260.0, 424.0);
    session.dispatch_touch(PortableTouchPhase::Ended, 260.0, 424.0);
    step_settle(&mut session);
    assert!(
        !session.a11y_nodes().iter().any(|n| n.label.as_deref() == Some("Inside Detail")),
        "expected M3NavStack right-swipe to pop pushed screen"
    );

    // Swipe M3SwipePager horizontally (dx = -160) to move from panel 0 -> panel 1.
    session.dispatch_touch(PortableTouchPhase::Began, 300.0, 560.0);
    session.dispatch_touch(PortableTouchPhase::Moved, 220.0, 562.0);
    session.dispatch_touch(PortableTouchPhase::Moved, 120.0, 563.0);
    session.dispatch_touch(PortableTouchPhase::Ended, 120.0, 563.0);
    step_settle(&mut session);
    assert!(
        session.a11y_nodes().iter().any(|n| n.label.as_deref() == Some("Studio Panel 1")),
        "expected horizontal swipe to advance M3SwipePager to page 1"
    );
}
