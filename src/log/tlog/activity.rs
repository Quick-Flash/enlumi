//! Text and parameter observations retain their MAVLink system/component identity.
use super::Record;
use crate::activity::{Builder, Channel, Content, Phase, Severity, Timing, Value};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Activity {
    pub builder: Builder,
    chunks: BTreeMap<(u8, u8, u16), Chunk>,
}
struct Chunk {
    order: usize,
    timing: Timing,
    severity: Severity,
    next: u8,
    text: Vec<u8>,
}
impl Record {
    fn bytes(&self, name: &str) -> Option<&[u8]> {
        let f = self.definition.fields.iter().find(|f| f.name == name)?;
        self.payload
            .get(f.offset..f.offset + f.kind.width() * f.count)
    }
    fn text(&self, name: &str) -> Option<String> {
        let b = self.bytes(name)?;
        Some(String::from_utf8_lossy(b.split(|b| *b == 0).next().unwrap_or_default()).into_owned())
    }
    fn byte(&self, name: &str) -> Option<u8> {
        self.bytes(name)?.first().copied()
    }
}
impl Activity {
    pub fn ingest(&mut self, r: &Record, order: usize, origin: u64) {
        let time = Timing::Exact((r.time - origin) as f64 / 1_000_000.);
        let source = format!("MAVLink {}.{}", r.system, r.component);
        match r.definition.name {
            "STATUSTEXT" => {
                let bytes = r.bytes("text").unwrap_or_default();
                let id = r
                    .bytes("id")
                    .and_then(|b| b.try_into().ok())
                    .map(u16::from_le_bytes)
                    .unwrap_or(0);
                let seq = r.byte("chunk_seq").unwrap_or(0);
                let key = (r.system, r.component, id);
                let severity = Severity(r.byte("severity").unwrap_or(255));
                if id == 0 {
                    self.builder.message(
                        1,
                        order,
                        time,
                        Channel::Messages,
                        Some(severity),
                        source,
                        r.text("text").unwrap_or_default(),
                        "STATUSTEXT · unchunked".into(),
                    );
                    return;
                }
                if seq == 0
                    && let Some(old) = self.chunks.remove(&key)
                {
                    self.emit(key, old, false);
                }
                if seq != 0 && self.chunks.get(&key).is_none_or(|c| c.next != seq) {
                    if let Some(old) = self.chunks.remove(&key) {
                        self.emit(key, old, false);
                    }
                    self.builder.message(
                        1,
                        order,
                        time,
                        Channel::Messages,
                        Some(severity),
                        source,
                        r.text("text").unwrap_or_default(),
                        format!("STATUSTEXT id={id} chunk={seq}; missing preceding chunk"),
                    );
                    return;
                }
                if !self.chunks.contains_key(&key)
                    && self.chunks.len() >= 128
                    && let Some(oldest) = self
                        .chunks
                        .iter()
                        .min_by_key(|(_, c)| c.order)
                        .map(|(key, _)| *key)
                    && let Some(old) = self.chunks.remove(&oldest)
                {
                    self.emit(oldest, old, false);
                }
                let chunk = self.chunks.entry(key).or_insert(Chunk {
                    order,
                    timing: time,
                    severity,
                    next: 0,
                    text: Vec::new(),
                });
                chunk
                    .text
                    .extend(bytes.iter().copied().take_while(|b| *b != 0));
                chunk.next = seq.saturating_add(1);
                if bytes.contains(&0) || seq == 255 || chunk.text.len() >= 12800 {
                    let c = self.chunks.remove(&key).unwrap();
                    self.emit(key, c, bytes.contains(&0));
                }
            }
            "SERIAL_CONTROL"
                if r.byte("device") == Some(10) && r.byte("flags").is_some_and(|f| f & 1 != 0) =>
            {
                let b = r.bytes("data").unwrap_or_default();
                let count = usize::from(r.byte("count").unwrap_or(0)).min(b.len());
                self.builder.message(
                    1,
                    order,
                    time,
                    Channel::Console,
                    None,
                    source,
                    String::from_utf8_lossy(&b[..count]).into_owned(),
                    "SERIAL_CONTROL · shell reply · bytes preserved".into(),
                );
            }
            "PARAM_VALUE" | "PARAM_EXT_VALUE" => {
                let name = r.text("param_id").unwrap_or_default();
                if name.is_empty() {
                    return;
                }
                let kind = r.byte("param_type").unwrap_or(255);
                let b = r.bytes("param_value").unwrap_or_default();
                let value = if r.definition.name == "PARAM_VALUE" {
                    if kind == 9 && b.len() == 4 {
                        Value::Float32(f32::from_le_bytes(b.try_into().unwrap()))
                    } else {
                        Value::Text(format!("wire {b:02x?} (type {kind}; encoding unspecified)"))
                    }
                } else {
                    match (kind, r.text("param_value").unwrap_or_default()) {
                        (9, text) => text
                            .parse::<f32>()
                            .map(Value::Float32)
                            .unwrap_or(Value::Text(text)),
                        (10, text) => text
                            .parse::<f64>()
                            .map(Value::Float)
                            .unwrap_or(Value::Text(text)),
                        (_, text) => Value::Text(text),
                    }
                };
                self.builder.parameter(
                    1,
                    order,
                    time,
                    source,
                    name,
                    value,
                    Phase::Observation,
                    format!(
                        "{} · param_type={kind} · observed reply, not confirmed edit time",
                        r.definition.name
                    ),
                );
            }
            "EVENT" => self.builder.push(
                1,
                order,
                time,
                Channel::Events,
                r.byte("log_levels").map(|levels| Severity(levels & 0x0f)),
                source,
                Content::Event {
                    namespace: format!("mavlink/{}", r.component),
                    id: r
                        .bytes("id")
                        .and_then(|b| b.try_into().ok())
                        .map(u32::from_le_bytes),
                },
                format!(
                    "Payload: {:02x?}",
                    &r.payload[..r
                        .definition
                        .fields
                        .iter()
                        .map(|f| f.offset + f.kind.width() * f.count)
                        .max()
                        .unwrap_or(0)]
                ),
            ),
            _ => {}
        }
    }
    fn emit(&mut self, (system, component, id): (u8, u8, u16), c: Chunk, complete: bool) {
        self.builder.message(
            1,
            c.order,
            c.timing,
            Channel::Messages,
            Some(c.severity),
            format!("MAVLink {system}.{component}"),
            String::from_utf8_lossy(&c.text).into_owned(),
            format!(
                "STATUSTEXT id={id}; {}",
                if complete {
                    "reassembled"
                } else {
                    "incomplete message; available chunks retained"
                }
            ),
        );
    }
    pub fn finish(mut self) -> Vec<crate::activity::Record> {
        for (key, c) in std::mem::take(&mut self.chunks) {
            self.emit(key, c, false);
        }
        self.builder.records.sort_by_key(|r| r.order);
        for (id, r) in self.builder.records.iter_mut().enumerate() {
            r.id = id;
        }
        self.builder.records
    }
}
