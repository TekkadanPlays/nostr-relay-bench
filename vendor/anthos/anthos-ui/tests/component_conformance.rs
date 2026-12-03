//! Compile-time and runtime conformance checks across every `gpui-kit` foundation and `anthos-ui` widget.

use std::time::{Duration, Instant};

use anthos_base::{motion_value::SpringState, SpringConfig};
use anthos_base::StateStyle;
use anthos_core::{
    motion, wcag_contrast, Appearance, ControlSize, Disableable, InteractionState, RadiusPreset,
    Selectable, Sizable, Space, StyleProfile, TextRole, Theme, WidgetStatus,
};
use anthos_icons::Icon;
use anthos_scroll::SmoothScrollViewport;
use anthos_text::Input;
use anthos_ui::*;
use gpui::{px, Styled};

fn assert_styled<T: Styled>() {}
fn assert_sizable<T: Sizable>() {}
fn assert_disableable<T: Disableable>() {}
fn assert_selectable<T: Selectable>() {}

#[test]
fn all_primary_widgets_implement_styled() {
    assert_styled::<Icon>();
    assert_styled::<Input>();
    assert_styled::<SmoothScrollViewport>();

    assert_styled::<Accordion>();
    assert_styled::<AccordionItem>();
    assert_styled::<Alert>();
    assert_styled::<AlertDialog>();
    assert_styled::<AppShell>();
    assert_styled::<AspectRatio>();
    assert_styled::<AutoHideHud>();
    assert_styled::<MediaTimeline>();
    assert_styled::<VideoSurface>();
    assert_styled::<Attachment>();
    assert_styled::<AttachmentGroup>();
    assert_styled::<AsyncImage>();
    assert_styled::<Avatar>();
    assert_styled::<AvatarGroup>();
    assert_styled::<Badge>();
    assert_styled::<Blockquote>();
    assert_styled::<BoundField>();
    assert_styled::<Bubble>();
    assert_styled::<BubbleGroup>();
    assert_styled::<BubbleReactions>();
    assert_styled::<Breadcrumb>();
    assert_styled::<Button>();
    assert_styled::<ButtonGroup>();
    assert_styled::<Calendar>();
    assert_styled::<Card>();
    assert_styled::<Carousel>();
    assert_styled::<CarouselItem>();
    assert_styled::<ChatMarkdown>();
    assert_styled::<Checkbox>();
    assert_styled::<CitationChip>();
    assert_styled::<CodeBlock>();
    assert_styled::<CodeEditor>();
    assert_styled::<Collapsible>();
    assert_styled::<ColorPicker>();
    assert_styled::<Combobox>();
    assert_styled::<CommandDialog>();
    assert_styled::<ConfidenceBadge>();
    assert_styled::<ContextMenu>();
    assert_styled::<DataTable>();
    assert_styled::<DatePicker>();
    assert_styled::<DateRangePicker>();
    assert_styled::<DescriptionList>();
    assert_styled::<Dialog>();
    assert_styled::<DockArea>();
    assert_styled::<Drawer>();
    assert_styled::<DropZone>();
    assert_styled::<DropdownMenu>();
    assert_styled::<EmptyState>();
    assert_styled::<Field>();
    assert_styled::<FieldDescription>();
    assert_styled::<FieldError>();
    assert_styled::<FieldGroup>();
    assert_styled::<FieldLabel>();
    assert_styled::<FieldSet>();
    assert_styled::<FileDropArea>();
    assert_styled::<FloatingHud>();
    assert_styled::<Gauge>();
    assert_styled::<GroupBox>();
    assert_styled::<HeaderBar>();
    assert_styled::<Heading>();
    assert_styled::<HoverCard>();
    assert_styled::<IconButton>();
    assert_styled::<InlineCode>();
    assert_styled::<InputGroup>();
    assert_styled::<InputGroupButton>();
    assert_styled::<InputGroupIcon>();
    assert_styled::<InputGroupText>();
    assert_styled::<InputOtp>();
    assert_styled::<InputOtpGroup>();
    assert_styled::<InputOtpSeparator>();
    assert_styled::<InputOtpSlot>();
    assert_styled::<Item>();
    assert_styled::<Kbd>();
    assert_styled::<Label>();
    assert_styled::<Lead>();
    assert_styled::<Lightbox>();
    assert_styled::<Link>();
    assert_styled::<MarkdownView>();
    assert_styled::<Marker>();
    assert_styled::<Menubar>();
    assert_styled::<MenubarCheckboxItem>();
    assert_styled::<MenubarItem>();
    assert_styled::<MenubarMenu>();
    assert_styled::<MenubarRadioItem>();
    assert_styled::<MenubarSeparator>();
    assert_styled::<Message>();
    assert_styled::<MessageAvatar>();
    assert_styled::<MessageGroup>();
    assert_styled::<MessageScroller>();
    assert_styled::<ModalShell>();
    assert_styled::<Muted>();
    assert_styled::<NavigationMenu>();
    assert_styled::<NavigationMenuContentItem>();
    assert_styled::<NavigationMenuLink>();
    assert_styled::<NavigationMenuTrigger>();
    assert_styled::<NumberInput>();
    assert_styled::<PageHeader>();
    assert_styled::<Pagination>();
    assert_styled::<Paragraph>();
    assert_styled::<Popover>();
    assert_styled::<Pressable>();
    assert_styled::<Progress>();
    assert_styled::<ProgressCircle>();
    assert_styled::<QrCode>();
    assert_styled::<Questionnaire>();
    assert_styled::<RadioGroup>();
    assert_styled::<RadioItem>();
    assert_styled::<Rating>();
    assert_styled::<ResizablePanelGroup>();
    assert_styled::<ReviewStatePill>();
    assert_styled::<RiskBadge>();
    assert_styled::<ScrollArea>();
    assert_styled::<SearchInput>();
    assert_styled::<SegmentedControl>();
    assert_styled::<Select>();
    assert_styled::<Separator>();
    assert_styled::<Scrim>();
    assert_styled::<SettingGroup>();
    assert_styled::<SettingItem>();
    assert_styled::<SettingPage>();
    assert_styled::<Sheet>();
    assert_styled::<Sidebar>();
    assert_styled::<SidebarGroup>();
    assert_styled::<SidebarMenuButton>();
    assert_styled::<SidebarShell>();
    assert_styled::<SidebarTrigger>();
    assert_styled::<Skeleton>();
    assert_styled::<Slider>();
    assert_styled::<SourceHighlight>();
    assert_styled::<Sparkline>();
    assert_styled::<Spinner>();
    assert_styled::<Statistic>();
    assert_styled::<StatusBar>();
    assert_styled::<StatusBarItem>();
    assert_styled::<Steps>();
    assert_styled::<Switch>();
    assert_styled::<TabStrip>();
    assert_styled::<Table>();
    assert_styled::<TabsContent>();
    assert_styled::<TabsList>();
    assert_styled::<Tag>();
    assert_styled::<TagInput>();
    assert_styled::<Text>();
    assert_styled::<Textarea>();
    assert_styled::<TimePicker>();
    assert_styled::<Timeline>();
    assert_styled::<TitleBar>();
    assert_styled::<Toast>();
    assert_styled::<Toggle>();
    assert_styled::<ToggleGroup>();
    assert_styled::<Toolbar>();
    assert_styled::<ToolbarGroup>();
    assert_styled::<ToolbarSeparator>();
    assert_styled::<Tooltip>();
    assert_styled::<Tour>();
    assert_styled::<Trace>();
    assert_styled::<TraceCollapsible>();
    assert_styled::<Tree>();
    assert_styled::<VirtualList>();
    assert_styled::<VirtualTable>();
    assert_styled::<WorkspaceShell>();
    assert_styled::<VStack>();
    assert_styled::<HStack>();
    assert_styled::<ResponsiveGrid>();
    assert_styled::<SplitView>();
    assert_styled::<SplitPane>();
    assert_styled::<Pane>();
    assert_styled::<Surface>();
    assert_styled::<SvgPicture>();
    assert_styled::<Page>();
    assert_styled::<Section>();
    assert_styled::<ActionBar>();
    assert_styled::<WebViewSurface>();
}

#[test]
fn interactive_widgets_implement_sizable_disableable_selectable() {
    assert_sizable::<Icon>();
    assert_sizable::<Input>();
    assert_sizable::<Avatar>();
    assert_sizable::<AvatarGroup>();
    assert_sizable::<Badge>();
    assert_sizable::<Breadcrumb>();
    assert_sizable::<Button>();
    assert_sizable::<ButtonGroup>();
    assert_sizable::<Calendar>();
    assert_sizable::<Checkbox>();
    assert_sizable::<CodeBlock>();
    assert_sizable::<ColorPicker>();
    assert_sizable::<Combobox>();
    assert_sizable::<DataTable>();
    assert_sizable::<DatePicker>();
    assert_sizable::<DateRangePicker>();
    assert_sizable::<DescriptionList>();
    assert_sizable::<Gauge>();
    assert_sizable::<InputGroup>();
    assert_sizable::<InputOtp>();
    assert_sizable::<InputOtpGroup>();
    assert_sizable::<InputOtpSlot>();
    assert_sizable::<Item>();
    assert_sizable::<Kbd>();
    assert_sizable::<Label>();
    assert_sizable::<Link>();
    assert_sizable::<NumberInput>();
    assert_sizable::<Pagination>();
    assert_sizable::<Progress>();
    assert_sizable::<ProgressCircle>();
    assert_sizable::<RadioGroup>();
    assert_sizable::<RadioItem>();
    assert_sizable::<Rating>();
    assert_sizable::<SearchInput>();
    assert_sizable::<SegmentedControl>();
    assert_sizable::<Select>();
    assert_sizable::<SidebarMenuButton>();
    assert_sizable::<Slider>();
    assert_sizable::<Spinner>();
    assert_sizable::<Steps>();
    assert_sizable::<Switch>();
    assert_sizable::<TabStrip>();
    assert_sizable::<Table>();
    assert_sizable::<TabsList>();
    assert_sizable::<Tag>();
    assert_sizable::<TagInput>();
    assert_sizable::<Textarea>();
    assert_sizable::<TimePicker>();
    assert_sizable::<Toggle>();
    assert_sizable::<ToggleGroup>();
    assert_sizable::<Toolbar>();
    assert_sizable::<ToolbarGroup>();
    assert_sizable::<Tree>();

    assert_disableable::<AccordionItem>();
    assert_disableable::<BreadcrumbItem>();
    assert_disableable::<Button>();
    assert_disableable::<ButtonGroup>();
    assert_disableable::<Calendar>();
    assert_disableable::<Checkbox>();
    assert_disableable::<CodeEditor>();
    assert_disableable::<Collapsible>();
    assert_disableable::<ColorPicker>();
    assert_disableable::<Combobox>();
    assert_disableable::<DatePicker>();
    assert_disableable::<DateRangePicker>();
    assert_disableable::<DropZone>();
    assert_disableable::<IconButton>();
    assert_sizable::<IconButton>();
    assert_sizable::<Pressable>();
    assert_disableable::<Input>();
    assert_disableable::<InputGroup>();
    assert_disableable::<InputOtp>();
    assert_disableable::<Item>();
    assert_disableable::<Link>();
    assert_disableable::<MenubarItem>();
    assert_disableable::<NumberInput>();
    assert_disableable::<Pagination>();
    assert_disableable::<Pressable>();
    assert_disableable::<Questionnaire>();
    assert_disableable::<RadioGroup>();
    assert_disableable::<RadioItem>();
    assert_disableable::<Rating>();
    assert_disableable::<SearchInput>();
    assert_disableable::<SegmentedControl>();
    assert_disableable::<Select>();
    assert_disableable::<SettingItem>();
    assert_disableable::<SidebarMenuButton>();
    assert_disableable::<Slider>();
    assert_disableable::<Steps>();
    assert_disableable::<Switch>();
    assert_disableable::<Tag>();
    assert_disableable::<TagInput>();
    assert_disableable::<Textarea>();
    assert_disableable::<TimePicker>();
    assert_disableable::<Toggle>();
    assert_disableable::<ToggleGroup>();

    assert_selectable::<Button>();
    assert_selectable::<Checkbox>();
    assert_selectable::<IconButton>();
    assert_selectable::<Item>();
    assert_selectable::<Pressable>();
    assert_selectable::<RadioItem>();
    assert_selectable::<SidebarMenuButton>();
    assert_selectable::<Switch>();
    assert_selectable::<Toggle>();
}

#[test]
fn control_size_tokens_scale_monotonically() {
    for pair in ControlSize::ALL.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!(a.height_px() < b.height_px());
        assert!(a.font_px() < b.font_px());
        assert!(a.pad_x_px() < b.pad_x_px());
        assert!(a.icon_px() < b.icon_px());
    }
}

#[test]
fn sharp_radius_zeroes_all_tokens_and_half_clamps_to_extent() {
    let sharp = Theme::default().with_radius(RadiusPreset::Sharp.pixels());
    assert_eq!(sharp.radius_xs(), px(0.0));
    assert_eq!(sharp.radius_sm(), px(0.0));
    assert_eq!(sharp.radius_md(), px(0.0));
    assert_eq!(sharp.radius_lg(), px(0.0));
    assert_eq!(sharp.radius_xl(), px(0.0));
    assert_eq!(sharp.radius_full(), px(0.0));
    assert_eq!(sharp.radius_half(px(24.0)), px(0.0));

    let rounded = Theme::default().with_radius(RadiusPreset::Default.pixels());
    assert_eq!(rounded.radius_half(px(24.0)), px(12.0));
    assert_eq!(RadiusPreset::Balanced.pixels(), px(8.0));
}

#[test]
fn search_input_hides_shortcut_by_default_and_supports_opt_in() {
    let bare = SearchInput::new("search_bare");
    assert!(bare.configured_shortcut().is_none());

    let keyed = SearchInput::new("search_keyed").shortcut("⌘K");
    assert_eq!(keyed.configured_shortcut().map(|s| s.as_ref()), Some("⌘K"));
}

#[test]
fn spring_physics_and_reduced_motion() {
    motion::set_reduced_motion(false);
    let mut state = SpringState::new(0.0, Instant::now());
    let cfg = SpringConfig::new(Duration::from_millis(240)).with_damping(0.85);
    let still_moving = state.step(1.0, cfg, 1.0 / 60.0);
    assert!(still_moving);
    assert!(state.value > 0.0 && state.value < 1.0);

    motion::set_reduced_motion(true);
    let mut snap_state = SpringState::new(0.0, Instant::now());
    let needs_more = snap_state.step(1.0, cfg, 1.0 / 60.0);
    assert!(!needs_more);
    assert_eq!(snap_state.value, 1.0);
    assert_eq!(snap_state.velocity, 0.0);
    motion::set_reduced_motion(false);
}

#[test]
fn surface_flattens_nested_cards_with_concentric_radii() {
    let theme = Theme::default();
    let (top_tone, top_r) = resolve_surface_geometry(SurfaceTone::Card, None, &theme);
    assert_eq!(top_tone, SurfaceTone::Card);
    assert_eq!(top_r, theme.radius_xl());

    let parent = SurfaceParentCtx {
        outer_radius: top_r,
        outer_pad: theme.space(Space::Lg),
        inside_card: true,
    };
    let (nested_tone, nested_r) = resolve_surface_geometry(SurfaceTone::Card, Some(parent), &theme);
    assert_eq!(nested_tone, SurfaceTone::Inset);
    assert!(nested_r <= top_r);

    let style = StateStyle::new().resolve_status(
        WidgetStatus::idle()
            .selected(true)
            .with_interaction(InteractionState::Hovered),
    );
    let _ = style;
}

#[test]
fn style_profiles_scale_borders_shadows_radii_and_body_leading() {
    let base = Theme::default();
    for profile in StyleProfile::ALL {
        let t = base.clone().with_profile(profile);
        assert_eq!(t.profile, profile);
        assert!(profile.border_alpha_scale() > 0.0);
        assert!(profile.shadow_strength() > 0.0);
        assert!(profile.radius_scale() > 0.0);
        assert!(profile.body_leading_scale() >= 1.0);

        let eff_border = t.effective_border();
        assert!(eff_border.a <= 1.0 && eff_border.a > 0.0);
        assert_eq!(
            t.with_radius(px(0.0)).control_radius(px(8.0)),
            px(0.0),
            "Sharp theme must keep control_radius at 0px for {profile:?}"
        );
    }

    let glass = base.clone().with_profile(StyleProfile::Glass);
    assert!(glass.card_surface_bg().a < glass.card.a);

    let editorial = base.clone().with_profile(StyleProfile::Editorial);
    assert!(
        editorial.text_spec(TextRole::Body).line_height > base.text_spec(TextRole::Body).line_height
    );
}

#[test]
fn theme_from_seed_enforces_wcag_aa_contrast_across_diverse_seeds() {
    let seeds = [
        ("#3b82f6", "#71717a"), // Vivid blue + Zinc
        ("#f59e0b", "#78716c"), // Warm amber + Stone
        ("#facc15", "#64748b"), // Bright yellow + Slate (stress light primary)
        ("#e11d48", "#6b7280"), // Rose crimson + Gray
        ("#2dd4bf", "#1e293b"), // Mint teal + Deep slate
    ];

    for (primary_hex, neutral_hex) in seeds {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::from_seed(primary_hex, neutral_hex, appearance);
            let pairs = [
                ("foreground/background", t.foreground, t.background),
                ("card_foreground/card", t.card_foreground, t.card),
                ("popover_foreground/popover", t.popover_foreground, t.popover),
                ("primary_foreground/primary", t.primary_foreground, t.primary),
                ("secondary_foreground/secondary", t.secondary_foreground, t.secondary),
                ("accent_foreground/accent", t.accent_foreground, t.accent),
                ("muted_foreground/muted", t.muted_foreground, t.muted),
                ("muted_foreground/background", t.muted_foreground, t.background),
                ("muted_foreground/card", t.muted_foreground, t.card),
                ("destructive_foreground/destructive", t.destructive_foreground, t.destructive),
                ("sidebar_foreground/sidebar", t.sidebar_foreground, t.sidebar),
            ];
            for (name, fg, bg) in pairs {
                let ratio = wcag_contrast(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "Seed ({primary_hex}, {neutral_hex}) {appearance:?} pair {name} failed WCAG AA: {ratio:.2}"
                );
            }
        }
    }

    for base in anthos_core::BaseColor::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(base, appearance);
            for (name, fg) in [
                ("status_success_fg", t.status_success_fg()),
                ("status_warning_fg", t.status_warning_fg()),
                ("status_active_fg", t.status_active_fg()),
            ] {
                let ratio = wcag_contrast(fg, t.background);
                assert!(
                    ratio >= 4.5,
                    "Base {base:?} {appearance:?} badge {name} failed WCAG AA contrast vs background: {ratio:.2}"
                );
            }
        }
    }
}

#[test]
fn text_roles_resolve_cleanly_and_metric_enables_tnum() {
    let theme = Theme::default();
    for role in TextRole::ALL {
        let spec = theme.text_spec(role);
        assert_eq!(spec.role, role);
        assert!(spec.size > px(0.0));
        assert!(spec.line_height >= spec.size);
    }

    let metric = theme.text_spec(TextRole::Metric);
    assert!(metric.tabular_nums);
    assert_eq!(metric.font_features().tag_value_list(), &[("tnum".to_string(), 1)]);

    let code = theme.text_spec(TextRole::Code);
    assert_eq!(code.font_family, theme.font_mono);
}

#[test]
fn blueprint_typography_and_controls_preserve_builders() {
    // Regression check: typography wrappers refine rather than overwrite default width,
    // and Slider supports explicit uncontrolled mode with on_change attached.
    let _heading = Heading::h1("Title").w(px(200.0));
    let _paragraph = Paragraph::new("Body").mt_2();
    let _lead = Lead::new("Lead").mb_1();
    let _muted = Muted::new("Muted").text_xs();
    let _slider = Slider::new("vol", 0.5).min(0.0).max(1.0).uncontrolled().on_change(|_, _, _| {});
    let _split = SplitView::new("sv", Button::new("a", "A"), Button::new("b", "B")).breakpoint(920.0);
}
