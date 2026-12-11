use crate::{
    action_button::ActionButtonProps,
    activity::{Channel, Record},
    activity_annotation::ActivityAnnotationSourceProps,
    activity_record::ActivityRecordProps,
    state::Workbench,
};
use std::{collections::BTreeSet, sync::Arc};
use zgui::prelude::*;
use zgui_ui::prelude::*;

#[component]
pub fn ActivityPane(workbench: Workbench) -> impl IntoView {
    install_stylesheet("enlumi-activity", include_str!("activity.css"));
    let ui = workbench.activity;
    let show_raw = RwSignal::new_local(false);
    let records = Memo::new(move |_| Arc::new(workbench.activity_records()));
    let filtered = Memo::new(move |_| {
        let channel = ui.channel.get();
        let filter = ui.filter();
        let query = filter.query.trim().to_lowercase();
        let focus: BTreeSet<_> = ui.focus_records.get().into_iter().collect();
        let names = ui.event_names.get();
        records.with(|r| {
            r.iter()
                .enumerate()
                .filter_map(|(i, r)| {
                    let matches = if focus.is_empty() {
                        r.matches(channel, &query, &filter.level)
                            || (r.matches(channel, "", &filter.level)
                                && r.event_key()
                                    .and_then(|key| names.get(&key))
                                    .is_some_and(|name| name.to_lowercase().contains(&query)))
                    } else {
                        focus.contains(&r.id)
                    };
                    matches.then_some(i)
                })
                .collect::<Vec<_>>()
        })
    });
    let port = NodeRef::new();
    let virtualized = zgui_ui::virtualize::Virtualize::new(
        port,
        Signal::derive_local(move || filtered.with(Vec::len)),
        42.,
        5,
    );
    let selected = Memo::new(move |_| {
        let id = ui.selected.get()?;
        records.with(|r| r.get(id).cloned())
    });
    let reveal = zgui::reactive::RenderEffect::new(move |_| {
        let Some(id) = ui.reveal.get() else {
            return;
        };
        if port.get().is_none() {
            return;
        }
        let index = filtered.with(|indices| {
            records.with(|records| indices.iter().position(|index| records[*index].id == id))
        });
        if let Some(index) = index {
            port.scroll_to(
                zgui::view::ScrollTarget::Offset(zgui::geom::Point::new(
                    zgui::geom::DevicePx(0.),
                    zgui::geom::DevicePx(index as f32 * 42. * port.scale()),
                )),
                zgui::view::ScrollBehavior::Instant,
            );
            ui.reveal.set(None);
        }
    });
    on_cleanup_local(move || drop(reveal));
    view! {column(class="activity-pane",a11y:label="Activity") {
        row(class="activity-tools") {
            Select(value=Binding::controlled(Signal::derive_local(move ||ui.channel.get().id().to_owned()),move |id:String|if let Some(channel)=Channel::from_id(&id){ui.channel.set(channel);ui.selected.set(None);ui.focus_records.set(Vec::new());show_raw.set(false);})) {
                SelectTrigger(label="Activity channel",class="activity-channel") {SelectValue()}
                SelectContent {for channel in ||Channel::ALL,key=|c|*c {SelectItem(value=channel.id()) {{channel.name()}}}}
            }
            ActivityAnnotationSource(workbench=workbench)
        }
        row(class="activity-tools") {
            Input(class="activity-search",placeholder="Search activity",a11y:label="Search activity",value=Binding::controlled(Signal::derive_local(move ||ui.filter().query),move |value:String|ui.set_filter(|f|f.query=value.chars().take(512).collect())))
            Select(value=Binding::controlled(Signal::derive_local(move ||ui.filter().level),move |level:String|ui.set_filter(|f|f.level=level))) {
                SelectTrigger(label="Activity filter",class="activity-filter") {SelectValue()}
                SelectContent {SelectItem(value="all") {"All records"} if move ||ui.channel.get()==Channel::Settings {SelectItem(value="changes") {"Changes only"}} else {SelectItem(value="warning") {"Warnings + errors"} SelectItem(value="error") {"Errors only"}}}
            }
        }
        if move ||!ui.focus_records.with(Vec::is_empty) {
            row(class="activity-tools") {
                text(class="muted",a11y:role=Role::Status) {{move ||format!("{} from plot",filtered.with(Vec::len))}}
                ActionButton(class="activity-clear-group",on:click=move |_|{ui.focus_records.set(Vec::new());ui.selected.set(None);}) {"Back to channel"}
            }
        }
        column(class="activity-body") {
            scroll(class="activity-list",node_ref=port,a11y:label="Recorded activity") {
                column(style:padding-top=move ||Some(format!("{}px",virtualized.window().lead)),style:padding-bottom=move ||Some(format!("{}px",virtualized.window().trail))) {
                    for index in move ||virtualized.indices(),key=|i|*i {ActivityRecord(workbench=workbench,record=Memo::new(move |_|{let index=filtered.with(|r|r.get(index).copied())?;records.with(|r|r.get(index).cloned())}))}
                }
                if move ||filtered.with(Vec::is_empty) {text(class="activity-empty muted") {{move ||if workbench.log.with(Option::is_none){"Open a log to view activity."}else{"No matching records."}}}}
            }
            if move ||selected.get().is_some() {
                scroll(class="activity-details",a11y:label="Activity record details") {
                  column(class="activity-detail-content") {
                    row(class="activity-detail-heading") {
                        text(class="heading") {{move ||selected.get().map(|r|r.channel.name()).unwrap_or_default()}}
                        ActionButton(icon=true,a11y:label="Close record details",on:click=move |_|{ui.selected.set(None);show_raw.set(false);}) {"×"}
                    }
                    Textarea(class="activity-full-text",read_only=true,label="Full recorded text",value=Binding::controlled(Signal::derive_local(move ||selected.get().map_or_else(String::new,|r|ui.event_names.with(|names|r.display_text(names)))),|_|{}))
                    for key in move ||selected.get().and_then(|r|r.event_key()),key=|key|key.clone() {
                        EventName(workbench=workbench,event_key=key)
                    }
                    text(class="muted") {{move ||selected.get().map_or_else(String::new,|r|if r.flight==0{format!("{} · file diagnostic",r.source)}else{format!("{} · Flight {} · stream order {}",r.source,r.flight,r.order)})}}
                    text(class="muted") {{move ||selected.get().map_or_else(String::new,|r|format!("{} · {}",r.timing.label(),r.timing.description()))}}
                    if move ||selected.get().is_some_and(|r|matches!(r.content,crate::activity::Content::Parameter{..})) {
                        ParameterHistory(records=records,selected=selected)
                    }
                    if move ||selected.get().is_some_and(|r|!r.raw.is_empty()) {
                        ActionButton(on:click=move |_|show_raw.update(|show| *show = !*show)) {text {{move ||if show_raw.get(){"Hide original fields"}else{"Show original fields"}}}}
                        if move ||show_raw.get() {
                            Textarea(class="activity-raw",read_only=true,label="Original record fields",value=Binding::controlled(Signal::derive_local(move ||selected.get().map_or_else(String::new,|r|r.raw)),|_|{}))
                        }
                    }
                  }
                }
            }
        }
    }}
}

#[component]
fn EventName(workbench: Workbench, event_key: String) -> impl IntoView {
    let ui = workbench.activity;
    let name = RwSignal::new_local(
        ui.event_names
            .with_untracked(|names| names.get(&event_key).cloned().unwrap_or_default()),
    );
    view! {row(class="activity-event-name") {
        Input(value=name,placeholder="Event name",a11y:label="Event name")
        ActionButton(a11y:label="Save event name",on:click=move |_|{
            let value = name.get_untracked();
            ui.name_event(event_key.clone(), &value);
            name.set(ui.event_names.with_untracked(|names|names.get(&event_key).cloned().unwrap_or_default()));
        }) {"Save"}
    }}
}
#[component]
fn ParameterHistory(
    records: Memo<Arc<Vec<Record>>>,
    selected: Memo<Option<Record>>,
) -> impl IntoView {
    let history = Memo::new(move |_| {
        let Some(selected) = selected.get() else {
            return Vec::new();
        };
        let crate::activity::Content::Parameter { name, .. } = selected.content else {
            return Vec::new();
        };
        records.with(|records|records.iter().filter(|r|r.flight==selected.flight&&r.source==selected.source&&matches!(&r.content,crate::activity::Content::Parameter{name:other,..}if *other==name)).cloned().collect::<Vec<_>>())
    });
    view! {column(class="activity-history") {text(class="heading") {"Parameter history"} text(class="muted") {{move ||format!("{} recorded observations",history.with(Vec::len))}} for record in move ||history.with(|h|h.iter().rev().take(30).cloned().collect::<Vec<_>>()),key=|r|r.id {text(class="activity-history-record") {{format!("{} · {}",record.timing.label(),record.text())}}}}}
}
