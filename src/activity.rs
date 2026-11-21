//! Format-independent recorded activity. Channel follows provenance, never severity.
use std::{collections::BTreeMap, fmt};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Settings,
    Console,
    Messages,
    Events,
    Import,
}
impl Channel {
    pub const ALL: [Self; 5] = [
        Self::Settings,
        Self::Console,
        Self::Messages,
        Self::Events,
        Self::Import,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::Console => "Console",
            Self::Messages => "MAVLink messages",
            Self::Events => "Events",
            Self::Import => "Import issues",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Console => "console",
            Self::Messages => "messages",
            Self::Events => "events",
            Self::Import => "import",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }
    pub fn annotation(self) -> &'static str {
        match self {
            Self::Settings => "Setting changes",
            _ => self.name(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Severity(pub u8);
impl Severity {
    pub fn name(self) -> &'static str {
        match self.0 {
            0 => "Emergency",
            1 => "Alert",
            2 => "Critical",
            3 => "Error",
            4 => "Warning",
            5 => "Notice",
            6 => "Info",
            7 => "Debug",
            _ => "Unknown",
        }
    }
    pub fn class(self) -> &'static str {
        if self.0 <= 3 {
            "activity-error"
        } else if self.0 == 4 {
            "activity-warning"
        } else {
            "muted"
        }
    }
    pub fn ulog(raw: u8) -> Self {
        Self(raw.checked_sub(b'0').filter(|v| *v <= 7).unwrap_or(raw))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Timing {
    Exact(f64),
    RecordPosition(f64),
    Unknown,
}
impl Timing {
    pub fn seconds(self) -> Option<f64> {
        match self {
            Self::Exact(t) | Self::RecordPosition(t) if t.is_finite() && t >= 0. => Some(t),
            _ => None,
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Exact(t) => format!("{t:.3} s"),
            Self::RecordPosition(t) => format!("≈{t:.3} s"),
            Self::Unknown => "Time unavailable".into(),
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Exact(_) => "Recorded timestamp",
            Self::RecordPosition(_) => {
                "Estimated record position: preceding recorded timestamp; actual change time unknown"
            }
            Self::Unknown => "No timestamp or usable record-position anchor",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Integer(i64),
    Float32(f32),
    Float(f64),
    Text(String),
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(v) => v.fmt(f),
            Self::Float32(v) => v.fmt(f),
            Self::Float(v) => v.fmt(f),
            Self::Text(v) => v.fmt(f),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Initial,
    Observation,
    Change,
    Repeated,
    Default,
}
impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Self::Initial => "Initial value",
            Self::Observation => "First observation",
            Self::Change => "Parameter change",
            Self::Repeated => "Repeated observation",
            Self::Default => "Default value",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Parameter {
        name: String,
        previous: Option<Value>,
        value: Value,
        phase: Phase,
    },
    Message(String),
    Event {
        namespace: String,
        id: Option<u32>,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: usize,
    pub flight: usize,
    pub order: usize,
    pub timing: Timing,
    pub channel: Channel,
    pub severity: Option<Severity>,
    pub source: String,
    pub content: Content,
    pub raw: String,
}
impl Record {
    pub fn text(&self) -> String {
        match &self.content {
            Content::Message(text) => text.clone(),
            Content::Event { id, .. } => {
                id.map_or_else(|| "Unknown event".into(), |id| format!("Event #{id}"))
            }
            Content::Parameter {
                name,
                previous,
                value,
                phase,
            } => {
                if *phase == Phase::Change {
                    format!(
                        "{name}: {} → {value}",
                        previous
                            .as_ref()
                            .map_or_else(|| "unknown".into(), ToString::to_string)
                    )
                } else {
                    format!("{name}: {value} · {}", phase.name())
                }
            }
        }
    }
    pub fn event_key(&self) -> Option<String> {
        match &self.content {
            Content::Event {
                namespace,
                id: Some(id),
            } => Some(format!("{namespace}/{id}")),
            _ => None,
        }
    }
    pub fn display_text(&self, names: &BTreeMap<String, String>) -> String {
        if let Some(name) = self.event_key().and_then(|key| names.get(&key)) {
            format!("{name} · {}", self.text())
        } else {
            self.text()
        }
    }
    pub fn is_change(&self) -> bool {
        matches!(
            self.content,
            Content::Parameter {
                phase: Phase::Change,
                ..
            }
        )
    }
    pub fn matches(&self, channel: Channel, query: &str, level: &str) -> bool {
        self.channel == channel
            && (level != "changes" || self.is_change())
            && match level {
                "warning" => self.severity.is_some_and(|s| s.0 <= 4),
                "error" => self.severity.is_some_and(|s| s.0 <= 3),
                _ => true,
            }
            && (query.is_empty()
                || format!("{} {} {}", self.text(), self.source, self.raw)
                    .to_lowercase()
                    .contains(query))
    }
}

#[derive(Default)]
pub struct Builder {
    pub records: Vec<Record>,
    values: BTreeMap<(usize, String, String), Value>,
}
impl Builder {
    #[allow(clippy::too_many_arguments)] // Importers supply provenance and payload together.
    pub fn message(
        &mut self,
        flight: usize,
        order: usize,
        timing: Timing,
        channel: Channel,
        severity: Option<Severity>,
        source: String,
        text: String,
        raw: String,
    ) {
        self.push(
            flight,
            order,
            timing,
            channel,
            severity,
            source,
            Content::Message(text),
            raw,
        );
    }
    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        flight: usize,
        order: usize,
        timing: Timing,
        channel: Channel,
        severity: Option<Severity>,
        source: String,
        content: Content,
        raw: String,
    ) {
        self.records.push(Record {
            id: self.records.len(),
            flight,
            order,
            timing,
            channel,
            severity,
            source,
            content,
            raw,
        });
    }
    #[allow(clippy::too_many_arguments)]
    pub fn parameter(
        &mut self,
        flight: usize,
        order: usize,
        timing: Timing,
        source: String,
        name: String,
        value: Value,
        mut phase: Phase,
        raw: String,
    ) {
        let key = (flight, source.clone(), name.clone());
        let previous = self.values.get(&key).cloned();
        if phase != Phase::Default {
            if matches!(phase, Phase::Observation | Phase::Change) {
                if previous.as_ref() == Some(&value) {
                    phase = Phase::Repeated;
                } else if previous.is_some() {
                    phase = Phase::Change;
                }
            }
            self.values.insert(key, value.clone());
        }
        self.records.push(Record {
            id: self.records.len(),
            flight,
            order,
            timing,
            channel: Channel::Settings,
            severity: None,
            source,
            content: Content::Parameter {
                name,
                previous,
                value,
                phase,
            },
            raw,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_repeats_and_sources_do_not_create_false_changes() {
        assert_eq!(Value::Float32(0.12).to_string(), "0.12");
        let mut b = Builder::default();
        for (source, phase, value) in [
            ("a", Phase::Initial, 1),
            ("a", Phase::Default, 9),
            ("a", Phase::Observation, 1),
            ("b", Phase::Observation, 4),
            ("a", Phase::Observation, 2),
        ] {
            b.parameter(
                1,
                0,
                Timing::Unknown,
                source.into(),
                "GAIN".into(),
                Value::Integer(value),
                phase,
                String::new(),
            );
        }
        assert_eq!(b.records.iter().filter(|r| r.is_change()).count(), 1);
        assert!(matches!(
            &b.records[4].content,
            Content::Parameter {
                previous: Some(Value::Integer(1)),
                value: Value::Integer(2),
                ..
            }
        ));
        assert_eq!(Timing::Unknown.seconds(), None);
        assert_eq!(
            Timing::RecordPosition(1.).description(),
            "Estimated record position: preceding recorded timestamp; actual change time unknown"
        );
    }
    #[test]
    fn channel_is_independent_of_severity() {
        let mut b = Builder::default();
        for channel in [Channel::Console, Channel::Messages] {
            b.message(
                1,
                0,
                Timing::Exact(0.),
                channel,
                Some(Severity(3)),
                "source".into(),
                "error".into(),
                String::new(),
            );
        }
        assert!(b.records[0].matches(Channel::Console, "error", "error"));
        assert!(!b.records[1].matches(Channel::Console, "", "all"));
        assert_eq!(Severity::ulog(b'4'), Severity(4));
        assert_eq!(Severity::ulog(255), Severity(255));
    }
}
