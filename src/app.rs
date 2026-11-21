use crate::action_button::ActionButtonProps;
use crate::analysis_workspace::AnalysisWorkspaceProps;
use crate::github_link::GithubLinkProps;
use crate::preferences::{LastLogDirectory, ThemePreference};
use crate::screenshot::ScreenshotProps;
use crate::trajectory_axes::TrajectoryWorkspaceProps;
use crate::view_picker::ViewPickerProps;
use crate::window_frame::WindowFrameProps;
use crate::workspace_picker::WorkspacePickerProps;
use crate::{
    browser::BrowserProps, filter_workspace::FilterWorkspaceProps, fps::FpsProps, state::Workbench,
    workspace::PlotWorkspaceProps,
};
use crate::{preset_browser::PresetBrowserProps, preset_dialog::PresetDialogProps};
use crate::{theme::AppThemeProps, theme_picker::ThemePickerProps};
use crate::{
    update_controls::UpdateControlsProps, update_notice::UpdateNoticeProps,
    update_state::UpdateState,
};
use std::path::PathBuf;
use zgui::prelude::*;
use zgui_ui::prelude::*;
use zgui_ui_primitives::Orientation;

#[component]
pub fn WorkbenchApp(
    initial_path: Option<PathBuf>,
    #[prop(default = false)] client_frame: bool,
    #[prop(default = ThemePreference::user())] preferences: ThemePreference,
    #[prop(default = LastLogDirectory::user())] log_directory: LastLogDirectory,
) -> impl IntoView {
    let workbench = Workbench::new();
    #[cfg(not(test))]
    crate::activity_state::install_preferences(workbench.activity);
    if let Some(path) = initial_path {
        workbench.open(path);
    }
    let palette = RwSignal::new_local(preferences.load());
    let corners = RwSignal::new_local(preferences.load_corners());
    #[cfg(test)]
    let updates = use_local_context::<UpdateState>().unwrap_or_else(UpdateState::new);
    #[cfg(not(test))]
    let updates = UpdateState::new();
    let drop_directory = log_directory.clone();
    view! {
        AppTheme(palette = palette,corners=corners) {
            WindowFrame(enabled = client_frame,
                on:drop:capture = move |event| {
                    match event.paths.as_slice() {
                        [] => return,
                        [path] => {
                            let _ = drop_directory.save(path);
                            workbench.open(path.clone());
                        }
                        _ => workbench.status.set("Drop one log file at a time".into()),
                    }
                    event.prevent_default();
                    event.stop_propagation();
                }) {
            column(class = "page workbench", class:workbench-dragging = move || workbench.drag.state.get().is_some_and(|drag| drag.3) || workbench.line_drag.state.get().is_some_and(|drag| drag.moving) || workbench.filter_input_ui.drag.get().is_some_and(|drag| drag.moving),
                on:key_down:capture = move |event| {
                    if event.modifiers.control() && !event.modifiers.alt() && !event.modifiers.meta() && matches!(&event.key,zgui::vocab::Key::Character(key) if matches!(key.as_str(),"`"|"~")) {workbench.toggle_activity();event.prevent_default();event.stop_propagation();return;}
                    if workbench.timeline_shortcut(event,event.modifiers) {event.prevent_default();event.stop_propagation();return;}
                    if event.key == zgui::vocab::Key::Named(zgui::vocab::NamedKey::Escape) && workbench.activity.drag.get_untracked().is_some() {workbench.cancel_activity_annotation();event.prevent_default();event.stop_propagation();return;}
                    if workbench.measurement_shortcut(event, event.modifiers) {
                        event.prevent_default();event.stop_propagation();return;
                    }
                    if event.key == zgui::vocab::Key::Named(zgui::vocab::NamedKey::Escape) && workbench.analysis().picking_range.get_untracked() {
                        workbench.analysis().picking_range.set(false); event.prevent_default(); event.stop_propagation(); return;
                    }
                    if event.key == zgui::vocab::Key::Named(zgui::vocab::NamedKey::Escape) && (workbench.geometry.editing.get_untracked() || workbench.geometry.library_drag.get_untracked().is_some() || workbench.bands.open.get_untracked()) {
                        workbench.cancel_band_source(); workbench.finish_geometry_editing(); event.prevent_default(); event.stop_propagation(); return;
                    }
                    if event.key == zgui::vocab::Key::Named(zgui::vocab::NamedKey::Escape) && workbench.filter_input_ui.drag.get_untracked().is_some() {
                        workbench.finish_filter_input_drag(true); event.prevent_default(); event.stop_propagation(); return;
                    }
                    if event.key == zgui::vocab::Key::Named(zgui::vocab::NamedKey::Escape) && (workbench.drag.state.get_untracked().is_some() || workbench.line_drag.state.get_untracked().is_some()) {
                        workbench.line_drag.cancel();
                        workbench.drag.state.set(None); workbench.drop_target.set(None); event.prevent_default(); event.stop_propagation();
                        workbench.filter_drop_active.set(false);
                    }
                }) {
                row(class = "toolbar") {
                    ActionButton(icon = true, class = "sidebar-toggle", class:setting-active = move || workbench.sidebar_visible.get(),
                        a11y:label = "Toggle fields sidebar", on:click = move |_| workbench.toggle_sidebar()) {
                        vector(class = "sidebar-toggle-icon", prop:viewBox = "0 0 20 20", prop:d = move || PropValue::from(if workbench.sidebar_visible.get() { "M2 3 H18 V17 H2 Z M7 3 V17 M14 7 L11 10 L14 13" } else { "M2 3 H18 V17 H2 Z M7 3 V17 M10 7 L13 10 L10 13" }), a11y:hidden = true)
                    }
                    ActionButton(class = "open-log", on:click = move |_| {
                        let last = log_directory.clone();
                        spawn_local(async move {
                            let start = last.load();
                            let path = blocking(move || {
                                let supported: Vec<_> = ["ulg", "ULG"].into_iter()
                                    .chain(crate::log::TLOG_EXTENSIONS.iter().copied())
                                    .chain(crate::log::BLACKBOX_EXTENSIONS.iter().copied()).collect();
                                let dialog = rfd::FileDialog::new();
                                let dialog = if let Some(start) = start { dialog.set_directory(start) } else { dialog };
                                dialog
                                    .add_filter("Supported logs", &supported)
                                    .add_filter("ULog", &["ulg", "ULG"])
                                    .add_filter("Blackbox", crate::log::BLACKBOX_EXTENSIONS)
                                    .add_filter("MAVLink telemetry", crate::log::TLOG_EXTENSIONS)
                                    .add_filter("All files", &["*"])
                                    .pick_file()
                            }).await;
                            if let Some(path) = path { let _ = last.save(&path); workbench.open(path); }
                        });
                    }) { "Open log" }
                    ActionButton(class = "equalize-panels", a11y:label = "Equalize dock panel sizes",
                        disabled = Signal::derive_local(move || !matches!(workbench.layout().get(), plot::workspace::layout::Layout::Split { .. })),
                        on:click = move |_| workbench.equalize_panels()) { "Equalize panels" }
                    WorkspacePicker(workbench=workbench)
                    ViewPicker(workbench=workbench)
                    text(class = "file-name") {{move || workbench.log.with(|log| log.as_ref().map_or_else(|| "Enlumi".into(), |log| log.name.clone()))}}
                    text(class = "status", a11y:role = Role::Status) {{move || workbench.status.get()}}
                    UpdateControls(state = updates)
                    Screenshot(workbench=workbench)
                    ActionButton(class="analyze-toggle",class:setting-active=move ||workbench.analysis().open.get(),on:click=move |_|{
                        if workbench.analysis().open.get_untracked() {workbench.analysis().open.set(false);workbench.analysis().picking_range.set(false);}
                        else {workbench.new_analysis();}
                        workbench.filters_open.set(false);workbench.trajectory_builder().open.set(false);
                    }) {"Analyze"}
                    ActionButton(class="create-2d-plot",class:setting-active=move ||workbench.trajectory_builder().open.get()&&!workbench.trajectory_builder().pane.trajectory.with(|s|s.as_ref().is_some_and(|s|s.map.is_some())),on:click=move |_|{if workbench.trajectory_builder().open.get_untracked()&&!workbench.trajectory_builder().pane.trajectory.with_untracked(|s|s.as_ref().is_some_and(|s|s.map.is_some())){workbench.trajectory_builder().open.set(false);}else{workbench.new_trajectory(false);}}) {"2D plot"}
                    ActionButton(class="create-flight-map",class:setting-active=move ||workbench.trajectory_builder().open.get()&&workbench.trajectory_builder().pane.trajectory.with(|s|s.as_ref().is_some_and(|s|s.map.is_some())),on:click=move |_|{if workbench.trajectory_builder().open.get_untracked()&&workbench.trajectory_builder().pane.trajectory.with_untracked(|s|s.as_ref().is_some_and(|s|s.map.is_some())){workbench.trajectory_builder().open.set(false);}else{workbench.new_flight_map();}}) {"Map"}
                    ThemePicker(palette = palette,corners=corners, preferences = preferences.clone())
                    row(class="toolbar-brand") {
                        GithubLink(workbench = workbench)
                        Fps()
                    }
                }
                PresetDialog(workbench=workbench)
                PresetBrowser(workbench=workbench)
                UpdateNotice(state = updates)
                row(class = "body") {
                    Browser(workbench = workbench)
                    if move || !workbench.filters_open.get() {
                        ResizablePanelGroup(direction = Orientation::Horizontal, label = "Plots and frequency analysis", class = "workbench-analysis-split") {
                            ResizablePanel(default_size = 75.0, min_size = 35.0, min_pixels = 350.0, label = "Plots", class = "analysis-plots-panel") {
                                column(class = "plot-page") { PlotWorkspace(workbench = workbench) }
                            }
                            if move ||workbench.trajectory_builder().open.get(){
                                ResizableHandle(label="Resize plot and coordinate builder panels",class="workspace-divider")
                                ResizablePanel(default_size=26.0,min_size=20.0,min_pixels=300.0,label="Coordinate plot builder",class="trajectory-side-panel"){
                                    TrajectoryWorkspace(workbench=workbench)
                                }
                            }
                            if move || workbench.analysis().open.get() {
                                ResizableHandle(label = "Resize plot and analysis panels", class = "workspace-divider")
                                ResizablePanel(default_size = 25.0, min_size = 25.0, min_pixels = 300.0, label = "Frequency analysis", class = "analysis-side-panel") {
                                    AnalysisWorkspace(workbench = workbench)
                                }
                            }
                        }
                    }
                    if move || workbench.filters_open.get() { FilterWorkspace(workbench = workbench) }
                }
            }
            }
        }
    }
}
