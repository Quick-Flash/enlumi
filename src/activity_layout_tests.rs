use super::*;
use crate::{browser::BrowserProps, theme::AppThemeProps, workspace::PlotWorkspaceProps};

fn activity_harness() -> (Harness<zgui::runtime::Runtime>, crate::state::Workbench) {
    let model = Rc::new(RefCell::new(None));
    let built = model.clone();
    let handler=app().with_size(1200.,800.).with_renderer(Box::new(|_,target|{let mut renderer=CaptureRenderer::new();renderer.configure(target);Ok(Box::new(renderer))})).with_stylesheet(format!("{}\n{}\n{}\n{}",plot::zgui_surface::stylesheet(),plot::zgui_time_series::stylesheet(),plot::zgui_workspace::stylesheet(),crate::theme::stylesheet())).into_handler(move ||{
        let workbench=crate::state::Workbench::new();workbench.log.set(Some(crate::activity_tests::log()));*built.borrow_mut()=Some(workbench);
        view!{AppTheme(palette=crate::theme::Palette::Slate){column(class="workbench page"){row(class="body"){Browser(workbench=workbench) column(class="plot-page"){PlotWorkspace(workbench=workbench)}}}}}
    }).unwrap();
    let mut harness = Harness::new(handler.into_runtime());
    harness.deliver_to_first(SurfaceEvent::Resized(Size::new(
        DevicePx(1200.),
        DevicePx(800.),
    )));
    harness.settle(256);
    let workbench = model.borrow().unwrap();
    (harness, workbench)
}
#[test]
fn activity_native_drag_is_plot_local_and_switching_sidebar_keeps_plot_space() {
    let (mut harness, workbench) = activity_harness();
    let first = workbench.pane();
    let second = workbench.add_plot(first.id, false, false);
    workbench.show_activity();
    harness.settle(128);
    let source = harness.app().windows()[0]
        .box_with_class("activity-annotation-source")
        .unwrap();
    let target = first.dock.node.window_bounds().unwrap();
    let (sx, sy) = (
        source.origin.x.0 + source.size.width.0 / 2.,
        source.origin.y.0 + source.size.height.0 / 2.,
    );
    let (tx, ty) = (
        target.origin.x.0 + target.size.width.0 * 0.5,
        target.origin.y.0 + target.size.height.0 * 0.5,
    );
    harness.deliver_to_first(pointer(PointerAction::Pressed, sx, sy));
    harness.deliver_to_first(pointer(PointerAction::Moved, tx, ty));
    harness.deliver_to_first(pointer(PointerAction::Released, tx, ty));
    harness.settle(256);
    assert!(
        first
            .activity_annotations
            .with_untracked(|channels| channels.contains(&crate::activity::Channel::Settings))
    );
    assert!(
        second
            .activity_annotations
            .with_untracked(std::collections::BTreeSet::is_empty)
    );
    let snapshot = workbench.capture_screenshot(Some(first)).unwrap();
    assert!(snapshot.contains("GAIN"));
    assert!(snapshot.contains("Setting changes"));
    assert!(
        harness.app().windows()[0]
            .box_with_class("activity-notification")
            .is_some()
    );
    for channel in [
        crate::activity::Channel::Console,
        crate::activity::Channel::Events,
    ] {
        assert!(workbench.attach_activity(first, channel));
    }
    workbench.activity.name_event("ulog/42".into(), "Armed");
    harness.settle(128);
    let marker = harness.app().windows()[0]
        .box_with_class("activity-notification")
        .unwrap();
    harness.deliver_to_first(pointer(
        PointerAction::Moved,
        marker.origin.x.0 + marker.size.width.0 / 2.,
        marker.origin.y.0 + marker.size.height.0 / 2.,
    ));
    harness.advance(Duration::from_millis(900));
    harness.settle(128);
    assert!(
        harness.app().windows()[0]
            .box_with_class("activity-marker-tooltip")
            .is_some()
    );
    click_class(&mut harness, "activity-notification");
    assert!(workbench.activity.open.get_untracked());
    assert_eq!(workbench.activity.selected.get_untracked(), Some(1));
    assert_eq!(
        workbench.activity.focus_records.get_untracked(),
        vec![1, 2, 4]
    );
    let open = first.dock.node.window_bounds().unwrap();
    click_class(&mut harness, "browser-fields-tab");
    assert!(!workbench.activity.open.get_untracked());
    let closed = first.dock.node.window_bounds().unwrap();
    assert_eq!(closed, open);
    assert!(
        harness.app().windows()[0]
            .box_with_class("activity-pane")
            .is_none()
    );
    assert!(
        first
            .activity_annotations
            .with_untracked(|channels| channels.contains(&crate::activity::Channel::Settings))
    );
    assert!(
        workbench
            .capture_screenshot(Some(first))
            .unwrap()
            .contains("3 records")
    );
    for (width, height) in [(650., 600.), (1200., 800.)] {
        harness.deliver_to_first(SurfaceEvent::Resized(Size::new(
            DevicePx(width),
            DevicePx(height),
        )));
        workbench.show_activity();
        harness.settle(256);
        let pane = harness.app().windows()[0]
            .box_with_class("activity-pane")
            .unwrap();
        assert!(pane.size.width.0 > 0. && pane.size.height.0 > 0.);
        assert!(pane.origin.x.0 >= 0. && pane.origin.y.0 >= 0.);
        workbench.toggle_activity();
        harness.settle(128);
    }
}
