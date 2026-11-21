use crate::{
    activity::{Channel, Record},
    state::Workbench,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use zgui::prelude::*;

#[cfg(not(test))]
pub fn install_preferences(ui: ActivityUi) {
    ui.load(Preference::load());
    let saved = StoredValue::new_local(ui.preference());
    let persistence = zgui::reactive::RenderEffect::new(move |_| {
        let value = ui.preference();
        if value != saved.get_value() {
            if let Err(e) = value.save() {
                eprintln!("Could not save Activity preferences: {e}");
            }
            saved.set_value(value);
        }
    });
    on_cleanup_local(move || drop(persistence));
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Filter {
    pub query: String,
    pub level: String,
}
impl Default for Filter {
    fn default() -> Self {
        Self {
            query: String::new(),
            level: "all".into(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preference {
    pub open: bool,
    pub channel: String,
    pub filters: Vec<Filter>,
    pub event_names: BTreeMap<String, String>,
}
impl Default for Preference {
    fn default() -> Self {
        let mut filters = vec![Filter::default(); 5];
        filters[0].level = "changes".into();
        Self {
            open: false,
            channel: "settings".into(),
            filters,
            event_names: BTreeMap::new(),
        }
    }
}
impl Preference {
    #[cfg(not(test))]
    fn path() -> Option<std::path::PathBuf> {
        crate::preferences::config_directory().map(|p| p.join("activity.json"))
    }
    #[cfg(not(test))]
    pub fn load() -> Self {
        Self::load_from(Self::path())
    }
    fn load_from(path: Option<std::path::PathBuf>) -> Self {
        path.and_then(|p| serde_json::from_str::<Self>(&std::fs::read_to_string(p).ok()?).ok())
            .unwrap_or_default()
    }
    #[cfg(not(test))]
    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(Self::path())
    }
    fn save_to(&self, path: Option<std::path::PathBuf>) -> std::io::Result<()> {
        use std::io::Write;
        let Some(p) = path else { return Ok(()) };
        let parent = p.parent().unwrap();
        std::fs::create_dir_all(parent)?;
        let mut f = tempfile::NamedTempFile::new_in(parent)?;
        f.write_all(serde_json::to_string(self)?.as_bytes())?;
        f.persist(p).map_err(|e| e.error)?;
        Ok(())
    }
}
#[derive(Clone, Copy)]
pub struct ActivityUi {
    pub open: RwSignal<bool, LocalStorage>,
    pub channel: RwSignal<Channel, LocalStorage>,
    pub filters: RwSignal<Vec<Filter>, LocalStorage>,
    pub selected: RwSignal<Option<usize>, LocalStorage>,
    pub reveal: RwSignal<Option<usize>, LocalStorage>,
    pub focus_records: RwSignal<Vec<usize>, LocalStorage>,
    pub event_names: RwSignal<BTreeMap<String, String>, LocalStorage>,
    pub drag: RwSignal<Option<(Channel, kurbo::Point, bool)>, LocalStorage>,
    pub target: RwSignal<Option<u64>, LocalStorage>,
}
impl ActivityUi {
    pub fn new() -> Self {
        let preference = Preference::default();
        Self {
            open: RwSignal::new_local(false),
            channel: RwSignal::new_local(Channel::Settings),
            filters: RwSignal::new_local(preference.filters),
            selected: RwSignal::new_local(None),
            reveal: RwSignal::new_local(None),
            focus_records: RwSignal::new_local(Vec::new()),
            event_names: RwSignal::new_local(preference.event_names),
            drag: RwSignal::new_local(None),
            target: RwSignal::new_local(None),
        }
    }
    pub fn load(self, p: Preference) {
        self.open.set(p.open);
        self.channel
            .set(Channel::from_id(&p.channel).unwrap_or(Channel::Settings));
        let mut filters = Preference::default().filters;
        for (index, (target, source)) in filters.iter_mut().zip(p.filters).enumerate() {
            if source.query.len() <= 2048
                && (if index == 0 {
                    &["all", "changes"][..]
                } else {
                    &["all", "warning", "error"][..]
                })
                .contains(&source.level.as_str())
            {
                *target = source;
            }
        }
        self.filters.set(filters);
        self.event_names.set(p.event_names);
    }
    pub fn preference(self) -> Preference {
        if reactive_graph::graph::Observer::get().is_some() {
            self.open.track();
            self.channel.track();
            self.filters.track();
            self.event_names.track();
        }
        Preference {
            open: self.open.get_untracked(),
            channel: self.channel.get_untracked().id().into(),
            filters: self.filters.get_untracked(),
            event_names: self.event_names.get_untracked(),
        }
    }
    pub fn filter(self) -> Filter {
        if reactive_graph::graph::Observer::get().is_some() {
            self.channel.track();
            self.filters.track();
        }
        let channel = self.channel.get_untracked();
        self.filters
            .with_untracked(|f| f[Channel::ALL.iter().position(|c| *c == channel).unwrap()].clone())
    }
    pub fn set_filter(self, update: impl FnOnce(&mut Filter)) {
        if !self.focus_records.with_untracked(Vec::is_empty) {
            self.selected.set(None);
            self.reveal.set(None);
        }
        self.focus_records.set(Vec::new());
        let channel = self.channel.get_untracked();
        self.filters
            .update(|f| update(&mut f[Channel::ALL.iter().position(|c| *c == channel).unwrap()]));
    }
    pub fn name_event(self, key: String, name: &str) {
        let name: String = name.trim().chars().take(128).collect();
        self.event_names.update(|names| {
            if name.is_empty() {
                names.remove(&key);
            } else {
                names.insert(key, name);
            }
        });
    }
}
impl Workbench {
    pub fn select_activity_group(self, ids: Vec<usize>) {
        let Some((id, channel, timing)) = self.log.with_untracked(|log| {
            let record = log.as_ref()?.activity.get(*ids.first()?)?;
            Some((record.id, record.channel, record.timing))
        }) else {
            return;
        };
        self.activity.channel.set(channel);
        self.activity.focus_records.set(ids);
        self.activity.selected.set(Some(id));
        self.activity.reveal.set(Some(id));
        if let Some(time) = timing.seconds() {
            let _ = self.timeline.pin(time);
        }
        self.show_activity();
    }
    pub fn show_activity(self) {
        self.sidebar_visible.set(true);
        self.activity.open.set(true);
    }
    pub fn show_fields(self) {
        self.sidebar_visible.set(true);
        self.cancel_activity_annotation();
        self.activity.open.set(false);
    }
    pub fn toggle_activity(self) {
        if self.activity.open.get_untracked() && self.sidebar_visible.get_untracked() {
            self.show_fields();
        } else {
            self.show_activity();
        }
    }
    pub fn activity_records(self) -> Vec<Record> {
        self.log.with(|l| {
            let Some(l) = l else { return Vec::new() };
            let mut records = l.activity.clone();
            for (index, text) in l.warnings.iter().enumerate() {
                records.push(Record {
                    id: l.activity.len() + index,
                    flight: 0,
                    order: index,
                    timing: crate::activity::Timing::Unknown,
                    channel: Channel::Import,
                    severity: Some(crate::activity::Severity(4)),
                    source: "Enlumi importer".into(),
                    content: crate::activity::Content::Message(text.clone()),
                    raw: String::new(),
                });
            }
            records
        })
    }
}

#[cfg(test)]
mod preference_tests {
    use super::*;
    #[test]
    fn activity_preference_file_is_atomic_and_recovers_invalid_json() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config/activity.json");
        let value = Preference {
            open: true,
            channel: "console".into(),
            ..Default::default()
        };
        value.save_to(Some(path.clone())).unwrap();
        assert_eq!(Preference::load_from(Some(path.clone())), value);
        std::fs::write(&path, "bad json").unwrap();
        assert_eq!(
            Preference::load_from(Some(path.clone())),
            Preference::default()
        );
        assert!(value.save_to(None).is_ok());
    }
}
