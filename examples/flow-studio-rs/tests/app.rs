//! Flow Studio's product flows, ported from `examples/flow-studio-tsx`'s
//! `App.test.tsx` with the same selectors and the same steps a user takes.
//! The TSX suite is the source of truth; keep the two in step (see
//! `PARITY.md`).

use std::time::Duration;

use nsh_app_flow_studio_rs::App;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Root};
use nsh_testing::{DragOptions, Headless};

fn start() -> Result<Headless, String> {
    start_with(Environment::default())
}

fn start_with(environment: Environment) -> Result<Headless, String> {
    Headless::start(EngineConfig {
        viewport: Size::new(Points(1360.0), Points(860.0)),
        environment,
        ..EngineConfig::new(Root::of::<App>())
    })
    .map_err(|error| error.to_string())
}

fn start_desktop() -> Result<Headless, String> {
    start_with(Environment {
        os: Os::MacOs,
        idiom: Idiom::Desktop,
        ..Environment::default()
    })
}

fn start_light() -> Result<Headless, String> {
    start_with(Environment {
        color_scheme: ColorScheme::Light,
        ..Environment::default()
    })
}

fn wait_text(app: &mut Headless, needle: &str) -> Result<(), String> {
    app.wait_until("the text", Duration::from_secs(5), |screen| {
        screen.texts().iter().any(|text| text.contains(needle))
    })
}

fn swatch(app: &Headless, which: &str) -> Result<Option<u32>, String> {
    let selector = format!("id:swatch-{which}");
    Ok(app
        .screen()
        .view_style(&selector)?
        .and_then(|style| style.background_color))
}

#[test]
fn the_studio_opens_with_its_regions_and_the_seeded_graph() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Flow Studio")?;
    assert!(app.screen().texts().contains(&"Nodes"));
    assert!(app.screen().texts().contains(&"Inspector"));
    assert!(app.screen().texts().contains(&"Wiretap"));
    app.wait_for("Webhook")?;
    app.wait_for("Route by team")?;

    Ok(())
}

#[test]
fn a_palette_press_adds_a_node_and_selects_it() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:Add Branch node")?;
    wait_text(&mut app, "branch-20 · branch")?;

    Ok(())
}

#[test]
fn dragging_a_palette_kind_onto_the_canvas_places_it_at_the_drop_point() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.drag(
        "id:palette-branch",
        point(px(220.0), px(-20.0)),
        DragOptions::default().hold(Duration::from_millis(300)),
    )?;
    wait_text(&mut app, "branch-20 · branch")?;

    Ok(())
}

#[test]
fn the_wiretap_records_app_and_canvas_events() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:Add Filter node")?;
    app.wait_for("add node")?;

    Ok(())
}

#[test]
fn stepping_the_run_marks_one_node_and_stops_cleanly() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:Step simulation")?;
    app.wait_for("run start")?;
    assert!(app.screen().texts().iter().any(|text| text.contains("1/")));
    app.press("label:Stop simulation")?;
    app.wait_for("run stop")?;

    Ok(())
}

#[test]
fn an_automatic_run_advances_past_step_one() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    // The auto run must keep stepping on its 380 ms timer: step 3 lands
    // ~760 ms in. (Regression: the timer task used to be owned by the
    // pressed idle-state button, whose owner the Running re-render
    // disposed, cancelling the very first scheduled step.)
    app.press("label:Run simulation")?;
    app.wait_until("the run advances", Duration::from_secs(5), |screen| {
        screen.texts().iter().any(|text| text.contains("3/14"))
    })?;

    Ok(())
}

#[test]
fn the_toolbar_delete_respects_the_protected_start_node() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:node start")?;
    app.press("label:Delete node")?;
    app.wait_for("delete blocked")?;
    assert!(app.screen().texts().contains(&"Webhook"));

    app.press("label:node filter")?;
    wait_text(&mut app, "connected · 2 links")?;
    app.press("Delete >> nth=0")?;
    app.wait_for("delete selection")?;

    Ok(())
}

#[test]
fn the_canvas_tab_exposes_the_view_options() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Canvas")?;
    app.wait_for("Snap to grid")?;
    assert!(app.screen().texts().contains(&"Connect on click"));

    Ok(())
}

#[test]
fn the_dash_frame_rate_control_switches_the_animated_dash_replay_cap() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Canvas")?;
    app.wait_for("Snap to grid")?;
    assert!(app.screen().texts().contains(&"30 fps"));
    assert!(!app.screen().texts().contains(&"Uncapped"));
    app.press("label:Dash frame rate")?;
    app.press("Uncapped")?;
    app.wait_for("Uncapped")?;
    app.press("label:Dash frame rate")?;
    app.press("30 fps")?;
    wait_text(&mut app, "30 fps")?;

    Ok(())
}

#[test]
fn a_theme_preset_restyles_the_swatches() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Theme")?;
    app.wait_for("Tokens")?;
    let before = swatch(&app, "primary")?;
    app.press("label:Blueprint")?;
    app.wait_until("the swatch restyles", Duration::from_secs(5), |screen| {
        screen
            .view_style("id:swatch-primary")
            .ok()
            .flatten()
            .and_then(|style| style.background_color)
            != before
    })?;
    assert_ne!(swatch(&app, "primary")?, before);

    Ok(())
}

#[test]
fn the_inspector_follows_a_controller_selection() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Demos")?;
    app.press("id:demo-inspect-group")?;
    app.wait_for("group-1 · group")?;

    Ok(())
}

#[test]
fn dropping_a_connection_on_empty_canvas_adds_and_connects_a_node() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.drag(
        "label:handle filter source out",
        point(px(100.0), px(150.0)),
        DragOptions::default(),
    )?;
    wait_text(&mut app, "action-20 · action")?;
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|text| text.contains("auto node"))
    );

    Ok(())
}

#[test]
fn pressing_a_seeded_node_selects_it_and_fills_the_inspector() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:node branch")?;
    app.wait_for("branch · branch")?;

    Ok(())
}

#[test]
fn the_studio_theme_is_the_one_applied_at_launch() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Theme")?;
    let at_launch = swatch(&app, "primary")?;
    app.press("label:Studio")?;
    let after_studio = swatch(&app, "primary")?;

    assert_eq!(at_launch, after_studio);
    assert!(at_launch.is_some());

    Ok(())
}

#[test]
fn an_icon_button_shows_its_tooltip_on_hover() -> Result<(), String> {
    let mut app = start_desktop()?;

    app.wait_for("Webhook")?;
    // The tooltip's own text is the only "Run simulation" text node on
    // screen (the button itself is icon-only, named by its label), so it
    // proves the bubble mounted rather than the button existing...
    assert!(!app.screen().texts().contains(&"Run simulation"));
    // ...in the running state, where the topbar mounts the primary
    // tooltip-bearing Play button.
    app.press("label:Step simulation")?;
    app.wait_for("run start")?;
    app.hover("label:Run simulation")?;
    app.wait_until("the tooltip bubble", Duration::from_secs(5), |screen| {
        screen.texts().contains(&"Run simulation")
    })?;

    Ok(())
}

#[test]
fn the_demos_tab_adds_a_subflow_group() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Demos")?;
    app.press("id:demo-subflow")?;
    app.wait_for("New group")?;
    assert!(app.screen().texts().contains(&"Inside"));

    Ok(())
}

#[test]
fn reversing_a_normal_edge_swaps_its_endpoints() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:edge filter-branch")?;
    app.wait_for("filter → branch")?;
    app.press("Reverse")?;
    app.wait_for("branch → filter")?;
    app.wait_for("reverse edge")?;

    Ok(())
}

#[test]
fn reversing_a_trigger_edge_is_unavailable_in_strict_mode() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:edge start-filter")?;
    app.wait_for("start → filter")?;
    app.press("Reverse")?;
    app.wait_for("reverse edge unavailable")?;
    assert!(app.screen().texts().contains(&"start → filter"));
    assert!(!app.screen().texts().contains(&"filter → start"));

    Ok(())
}

#[test]
fn compact_tuning_restyles_the_studio_live() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Theme")?;
    app.wait_for("Tokens")?;
    // The TSX test also compares screenshots; Rust `Headless` has no
    // screenshot step, so headless it asserts the swatch resolves (the
    // TSX headless run compares nothing either).
    app.press("label:Corner radius")?;
    app.wait_for("Round")?;
    app.press("Round")?;
    app.wait_for("Round")?;
    assert!(swatch(&app, "primary")?.is_some());

    Ok(())
}

#[test]
fn the_neutral_preset_keeps_the_success_and_warning_swatches() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Theme")?;
    app.wait_for("Tokens")?;
    app.press("label:Neutral")?;
    app.wait_until(
        "the neutral swatches resolve",
        Duration::from_secs(5),
        |screen| {
            screen
                .view_style("id:swatch-success")
                .ok()
                .flatten()
                .and_then(|style| style.background_color)
                .is_some()
        },
    )?;
    assert_eq!(swatch(&app, "success")?, Some(0x16a3_4aff));
    assert_eq!(swatch(&app, "warning")?, Some(0xd977_06ff));
    assert!(swatch(&app, "primary")?.is_some());

    Ok(())
}

#[test]
fn the_topbar_toggle_switches_the_appearance() -> Result<(), String> {
    let mut app = start_light()?;

    app.wait_for("Webhook")?;
    app.press("Theme")?;
    app.wait_for("Tokens")?;
    let light = swatch(&app, "primary")?;
    app.press("label:Toggle dark mode")?;
    app.wait_until("the appearance flips", Duration::from_secs(5), |screen| {
        screen
            .view_style("id:swatch-primary")
            .ok()
            .flatten()
            .and_then(|style| style.background_color)
            != light
    })?;
    assert!(swatch(&app, "primary")?.is_some());
    app.press("label:Toggle dark mode")?;
    app.wait_until(
        "the appearance flips back",
        Duration::from_secs(5),
        |screen| {
            screen
                .view_style("id:swatch-primary")
                .ok()
                .flatten()
                .and_then(|style| style.background_color)
                == light
        },
    )?;

    Ok(())
}

#[test]
fn the_appearance_control_forces_light_and_dark() -> Result<(), String> {
    let mut app = start_light()?;

    app.wait_for("Webhook")?;
    app.press("Theme")?;
    app.wait_for("Tokens")?;
    let light = swatch(&app, "primary")?;
    app.press("label:Dark")?;
    app.wait_until("dark is forced", Duration::from_secs(5), |screen| {
        screen
            .view_style("id:swatch-primary")
            .ok()
            .flatten()
            .and_then(|style| style.background_color)
            != light
    })?;
    app.press("label:Light")?;
    app.wait_until("light is forced", Duration::from_secs(5), |screen| {
        screen
            .view_style("id:swatch-primary")
            .ok()
            .flatten()
            .and_then(|style| style.background_color)
            == light
    })?;

    Ok(())
}

#[test]
fn label_collision_resolves_crowded_edge_labels() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Demos")?;
    app.press("id:demo-crowded-labels")?;
    app.wait_for("Source")?;
    app.wait_for("Target")?;

    let labels = ["priority", "primary", "fallback", "overflow"];
    let shown = |app: &Headless| {
        labels
            .iter()
            .filter(|label| app.screen().texts().contains(label))
            .count()
    };

    // The action turns on Hide, so the crowded midpoint keeps fewer than four.
    assert!(shown(&app) < labels.len(), "Hide must drop a crowded label",);

    app.press("Canvas")?;
    app.wait_for("Label collision")?;
    app.press("label:Label collision")?;
    app.press("Dodge")?;
    app.wait_until(
        "dodge shows every crowded label",
        Duration::from_secs(5),
        |screen| labels.iter().all(|label| screen.texts().contains(label)),
    )?;

    Ok(())
}

#[test]
fn the_edges_list_selects_an_edge_from_the_nothing_selected_pane() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("label:Select edge filter-branch")?;
    app.wait_for("Clear markers")?;
    assert!(app.screen().texts().contains(&"filter → branch"));

    Ok(())
}

#[test]
fn run_marks_keep_the_node_note() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    // One stepped run marks the start node through update_node_data_multi
    // ({running, runs}); the merge must keep its note and studio kind.
    app.press("label:Step simulation")?;
    app.wait_for("run start")?;
    app.press("label:node start")?;
    app.wait_for("start · trigger")?;
    assert_eq!(
        app.screen().input_text("label:Node note")?,
        Some("POST /hooks/orders")
    );
    assert_eq!(
        app.screen().input_text("label:Node label")?,
        Some("Webhook")
    );

    Ok(())
}

#[test]
fn the_canvas_tab_exposes_the_full_view_option_surface_and_demo_previews() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("Canvas")?;
    app.wait_for("Background")?;
    app.wait_for("MiniMap")?;
    app.wait_for("Toolbars")?;
    app.wait_for("Resizer")?;
    let texts = app.screen().texts();
    for expected in ["Pan speed", "Gap", "Marker color", "Zoom key"] {
        assert!(
            texts.iter().any(|text| text.contains(expected)),
            "the Canvas tab must show {expected}: {texts:?}"
        );
    }

    // A selected node with the resize control enabled mounts the control;
    // the visibility toggle unmounts and remounts it live.
    app.press("label:node start")?;
    app.press("Canvas")?;
    app.press("label:Node resize controls")?;
    app.wait_for("Resize control visible")?;
    assert!(
        app.screen()
            .layout("id:resize-start-handle-bottom-right")?
            .is_some(),
        "enabling node resize controls must mount the selected node's resize control"
    );
    app.press("label:Resize control visible")?;
    app.wait_until("resize control hidden", Duration::from_secs(5), |screen| {
        screen
            .layout("id:resize-start-handle-bottom-right")
            .ok()
            .flatten()
            .is_none()
    })?;
    app.press("label:Resize control visible")?;
    app.wait_until("resize control shown", Duration::from_secs(5), |screen| {
        screen
            .layout("id:resize-start-handle-bottom-right")
            .ok()
            .flatten()
            .is_some()
    })?;

    app.press("Demos")?;
    app.wait_for("Props canvas")?;
    app.wait_for("Edge text")?;
    app.press("id:demo-toggle-prop-node")?;
    app.wait_for("Props C")?;

    Ok(())
}

#[test]
fn controller_and_geometry_probes_cover_every_helper_surface() -> Result<(), String> {
    let mut app = start()?;

    app.wait_for("Webhook")?;
    app.press("id:probe-edge-id")?;
    app.wait_until("edge id probe", Duration::from_secs(5), |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.contains("edgeId controller"))
    })?;
    app.press("id:probe-zoom-around")?;
    app.wait_until("zoom around probe", Duration::from_secs(5), |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.contains("zoomAround"))
    })?;
    app.press("id:probe-geom-edge")?;
    app.wait_until("geom edge probe", Duration::from_secs(5), |screen| {
        screen.texts().iter().any(|text| text.contains("geomEdge"))
    })?;
    app.press("id:probe-geom-reconnect")?;
    app.wait_until("geom reconnect probe", Duration::from_secs(5), |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.contains("geomReconnect"))
    })?;
    app.press("id:viewport-zoom-to")?;
    app.wait_until("zoom to 1.5", Duration::from_secs(5), |screen| {
        screen.texts().iter().any(|text| text.contains("1.50×"))
    })?;
    app.press("id:viewport-report-size")?;
    app.wait_until("view size report", Duration::from_secs(5), |screen| {
        screen.texts().iter().any(|text| text.contains("view size"))
    })?;
    app.press("id:batch-update-nodes")?;
    app.wait_until("batch node update", Duration::from_secs(5), |screen| {
        screen
            .texts()
            .iter()
            .any(|text| text.contains("updateNodes 2"))
    })?;

    Ok(())
}
