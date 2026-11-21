use crate::{
    activity::{Builder, Channel, Content, Phase, Severity, Timing, Value},
    activity_state::Preference,
    browser::BrowserProps,
    state::Workbench,
};
use std::{path::Path, sync::Arc};
use zgui::prelude::*;
use zgui_testkit_view::Window;
use zgui_ui_tokens::prelude::*;

fn nodes(window: &Window, class: &str) -> Vec<NodeId> {
    let mut stack = vec![window.root];
    let mut out = Vec::new();
    while let Some(node) = stack.pop() {
        stack.extend(window.dom.tree().children(node));
        if window
            .dom
            .tree()
            .classes(node)
            .contains(&zgui::view::ClassName::new(class))
        {
            out.push(node);
        }
    }
    out
}
fn click(window: &Window, node: NodeId) {
    window.dispatcher().send_to(
        node,
        zgui::vocab::EventKind::Click,
        zgui::vocab::Payload::Pointer(zgui::vocab::PointerEvent::mouse(zgui::geom::Point::new(
            zgui::geom::CssPx(0.),
            zgui::geom::CssPx(0.),
        ))),
    );
    window.frame();
}
pub(crate) fn log() -> Arc<crate::log::LogStore> {
    let mut log = crate::log::LogStore::read(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/esc_status_log.ulg"
    )))
    .unwrap();
    let mut b = Builder::default();
    for (phase, value, time) in [
        (Phase::Initial, 1., Timing::Unknown),
        (Phase::Change, 2., Timing::Exact(1.)),
    ] {
        b.parameter(
            1,
            0,
            time,
            "test".into(),
            "GAIN".into(),
            Value::Float(value),
            phase,
            String::new(),
        );
    }
    for (channel, text) in [
        (Channel::Console, "console-only\nfull console text"),
        (Channel::Messages, "mavlink-only"),
    ] {
        b.message(
            1,
            1,
            Timing::Exact(1.),
            channel,
            Some(Severity(3)),
            "source".into(),
            text.into(),
            String::new(),
        );
    }
    b.push(
        1,
        2,
        Timing::Exact(1.),
        Channel::Events,
        Some(Severity(4)),
        "ULog event/0".into(),
        Content::Event {
            namespace: "ulog".into(),
            id: Some(42),
        },
        "[original data]".into(),
    );
    log.activity = b.records;
    Arc::new(log)
}

#[test]
fn activity_switches_with_fields_and_preserves_annotations() {
    let window = Window::open();
    let workbench = window.scope.with(Workbench::new);
    workbench.log.set(Some(log()));
    let pane = workbench.pane();
    assert!(workbench.attach_activity(pane, Channel::Settings));
    let mut built = window.scope.with(|| {
        view! {ThemeProvider {Browser(workbench=workbench)}}
            .into_view()
            .build(&mut window.cx.cx())
    });
    built.mount(&window.dom_handle, window.root, None);
    window.frame();
    assert!(nodes(&window, "activity-pane").is_empty());
    workbench.show_activity();
    window.frame();
    assert_eq!(nodes(&window, "activity-pane").len(), 1);
    assert!(nodes(&window, "browser-fields").is_empty());
    workbench.activity.channel.set(Channel::Console);
    workbench
        .activity
        .set_filter(|f| f.query = "console".into());
    window.frame();
    let close = nodes(&window, "browser-fields-tab")[0];
    click(&window, close);
    assert!(!workbench.activity.open.get_untracked());
    assert!(nodes(&window, "activity-pane").is_empty());
    assert_eq!(nodes(&window, "browser-fields").len(), 1);
    assert!(
        pane.activity_annotations
            .with_untracked(|channels| channels.contains(&Channel::Settings))
    );
    assert_eq!(workbench.panes().get_untracked().len(), 1);
    workbench.log.set(Some(log()));
    window.frame();
    assert!(
        !workbench.activity.open.get_untracked(),
        "Incoming messages must not reopen Activity"
    );
    workbench.toggle_activity();
    window.frame();
    assert_eq!(workbench.activity.channel.get_untracked(), Channel::Console);
    assert_eq!(workbench.activity.filter().query, "console");
    assert_eq!(nodes(&window, "activity-pane").len(), 1);
}
#[test]
fn activity_channels_and_filters_remain_separate_and_cluster_selection_is_explicit() {
    let window = Window::open();
    let workbench = window.scope.with(Workbench::new);
    workbench.log.set(Some(log()));
    workbench.show_activity();
    let mut built = window.scope.with(|| {
        view! {ThemeProvider {Browser(workbench=workbench)}}
            .into_view()
            .build(&mut window.cx.cx())
    });
    built.mount(&window.dom_handle, window.root, None);
    window.frame();
    workbench.activity.channel.set(Channel::Console);
    window.frame();
    assert!(
        window
            .dom
            .tree()
            .text_content(window.root)
            .contains("console-only")
    );
    assert!(
        !window
            .dom
            .tree()
            .text_content(window.root)
            .contains("mavlink-only")
    );
    workbench
        .activity
        .set_filter(|f| f.query = "console".into());
    workbench.activity.channel.set(Channel::Messages);
    window.frame();
    assert!(
        window
            .dom
            .tree()
            .text_content(window.root)
            .contains("mavlink-only")
    );
    assert!(
        !window
            .dom
            .tree()
            .text_content(window.root)
            .contains("console-only")
    );
    assert!(workbench.activity.filter().query.is_empty());
    workbench.select_activity_group(vec![1]);
    window.frame();
    assert_eq!(
        workbench.activity.channel.get_untracked(),
        Channel::Settings
    );
    assert_eq!(workbench.timeline.time.get_untracked(), Some(1.));
    assert_eq!(workbench.activity.selected.get_untracked(), Some(1));
    workbench.activity.name_event("ulog/42".into(), "Armed");
    workbench.select_activity_group(vec![2, 4]);
    window.frame();
    let text = window.dom.tree().text_content(window.root);
    assert!(text.contains("console-only"));
    assert!(text.contains("Armed"));
    workbench.activity.channel.set(Channel::Events);
    workbench
        .activity
        .set_filter(|filter| filter.query = "armed".into());
    window.frame();
    assert!(
        window
            .dom
            .tree()
            .text_content(window.root)
            .contains("Armed")
    );
}
#[test]
fn activity_notifications_attach_remove_and_duplicate_per_plot() {
    let window = Window::open();
    let workbench = window.scope.with(Workbench::new);
    workbench.log.set(Some(log()));
    let first = workbench.pane();
    let second = workbench.add_plot(first.id, false, false);
    assert!(
        !first
            .activity_annotations
            .with_untracked(|channels| channels.contains(&Channel::Settings))
    );
    assert!(workbench.attach_activity(first, Channel::Settings));
    assert!(
        !second
            .activity_annotations
            .with_untracked(|channels| channels.contains(&Channel::Settings))
    );
    workbench.duplicate_plot(first);
    assert!(
        workbench
            .pane()
            .activity_annotations
            .with_untracked(|channels| channels.contains(&Channel::Settings))
    );
    first.activity_annotations.set(Default::default());
    assert!(
        workbench
            .pane()
            .activity_annotations
            .with_untracked(|channels| channels.contains(&Channel::Settings))
    );
}
#[test]
fn activity_preference_roundtrip_validates_filters_and_keeps_event_names() {
    let window = Window::open();
    let ui = window.scope.with(crate::activity_state::ActivityUi::new);
    let p = Preference {
        open: true,
        channel: "console".into(),
        event_names: [("ulog/42".into(), "Armed".into())].into(),
        ..Default::default()
    };
    let restored: Preference = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    ui.load(restored);
    assert_eq!(ui.preference(), p);
    ui.channel.set(Channel::Messages);
    assert_eq!(ui.filter().level, "all");
    ui.channel.set(Channel::Settings);
    assert_eq!(ui.filter().level, "changes");
    ui.load(Preference {
        channel: "unknown".into(),
        filters: vec![crate::activity_state::Filter {
            query: "x".repeat(10000),
            level: "invalid".into(),
        }],
        ..Default::default()
    });
    assert_eq!(ui.channel.get_untracked(), Channel::Settings);
    assert!(ui.filter().query.is_empty());
    assert!(ui.event_names.with_untracked(|names| names.is_empty()));
}
