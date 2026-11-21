use crate::{activity::Record, state::Workbench};
use zgui::prelude::*;
#[component]
pub fn ActivityRecord(workbench: Workbench, record: Memo<Option<Record>>) -> impl IntoView {
    let select = move || {
        if let Some(r) = record.get_untracked() {
            workbench.activity.selected.set(Some(r.id));
            if let Some(t) = r.timing.seconds() {
                let _ = workbench.timeline.pin(t);
            }
        }
    };
    let summary = move || {
        record.get().map_or_else(String::new, |r| {
            workbench
                .activity
                .event_names
                .with(|names| r.display_text(names))
        })
    };
    view! {control(class="activity-record",tabindex=Focus::Sequential,a11y:role=Role::Button,a11y:label=move ||format!("{} {}",record.get().map_or_else(String::new,|r|r.timing.label()),summary()),class:activity-record-selected=move ||record.get().is_some_and(|r|workbench.activity.selected.get()==Some(r.id)),on:click=move |_|select(),on:key_down=move |e|{if matches!(e.key,zgui::vocab::Key::Named(zgui::vocab::NamedKey::Enter|zgui::vocab::NamedKey::Space)){select();e.prevent_default();}}) {
        text(class="activity-time muted") {{move ||record.get().map_or_else(String::new,|r|r.timing.label())}}
        column(class="activity-record-body") {
            row(class="activity-record-meta") {text(class="muted",class:activity-error=move ||record.get().and_then(|r|r.severity).is_some_and(|s|s.class()=="activity-error"),class:activity-warning=move ||record.get().and_then(|r|r.severity).is_some_and(|s|s.class()=="activity-warning")) {{move ||record.get().and_then(|r|r.severity).map_or_else(String::new,|s|s.name().into())}} text(class="muted activity-source") {{move ||record.get().map_or_else(String::new,|r|r.source)}}}
            text(class="activity-summary") {{move ||summary().lines().next().unwrap_or_default().to_owned()}}
        }
    }}
}
