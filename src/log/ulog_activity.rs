use crate::activity::{Builder, Channel, Content, Phase, Severity, Timing, Value};
#[cfg(test)]
#[path = "ulog_activity_tests.rs"]
mod tests;
use px4_ulog::stream_parser::{
    Message,
    model::{DataMessage, LogStage, ParameterDefaultMessage, ParameterMessage},
};

fn relative(timestamp: u64, origin: u64) -> Option<f64> {
    timestamp.checked_sub(origin).map(|t| t as f64 / 1_000_000.)
}
pub(super) fn ingest(
    builder: &mut Builder,
    message: &Message<'_>,
    order: usize,
    origin: u64,
    anchor: &mut Option<f64>,
) {
    let position = || anchor.map_or(Timing::Unknown, Timing::RecordPosition);
    match message {
        Message::ParameterMessage(parameter) => {
            let (name, value, stage) = match parameter {
                ParameterMessage::Int32(n, v, s) => (*n, Value::Integer(i64::from(*v)), s),
                ParameterMessage::Float(n, v, s) => (*n, Value::Float32(*v), s),
            };
            builder.parameter(
                1,
                order,
                if *stage == LogStage::Definitions {
                    Timing::Unknown
                } else {
                    position()
                },
                "ULog parameters".into(),
                name.into(),
                value,
                if *stage == LogStage::Definitions {
                    Phase::Initial
                } else {
                    Phase::Change
                },
                format!("ULog P · {stage:?} · no timestamp in record"),
            );
        }
        Message::ParameterDefaultMessage(parameter) => {
            let (name, value, flags) = match parameter {
                ParameterDefaultMessage::Int32(n, v, f) => (*n, Value::Integer(i64::from(*v)), f),
                ParameterDefaultMessage::Float(n, v, f) => (*n, Value::Float32(*v), f),
            };
            builder.parameter(
                1,
                order,
                Timing::Unknown,
                "ULog parameters".into(),
                name.into(),
                value,
                Phase::Default,
                format!("ULog Q · default flags {flags:#04x}"),
            );
        }
        Message::LoggedMessage(m) => {
            let time = relative(m.timestamp, origin);
            if time.is_some() {
                *anchor = time;
            }
            builder.message(
                1,
                order,
                time.map_or(Timing::Unknown, Timing::Exact),
                Channel::Console,
                Some(Severity::ulog(m.log_level)),
                "ULog L".into(),
                m.logged_message.into(),
                format!("timestamp={} µs; raw level={}", m.timestamp, m.log_level),
            );
        }
        Message::TaggedLoggedMessage(m) => {
            let time = relative(m.timestamp, origin);
            if time.is_some() {
                *anchor = time;
            }
            builder.message(
                1,
                order,
                time.map_or(Timing::Unknown, Timing::Exact),
                Channel::Console,
                Some(Severity::ulog(m.log_level)),
                format!("ULog C · tag {}", m.tag),
                m.logged_message.into(),
                format!(
                    "timestamp={} µs; tag={}; raw level={}",
                    m.timestamp, m.tag, m.log_level
                ),
            );
        }
        Message::DropoutMessage(m) => builder.message(
            1,
            order,
            position(),
            Channel::Import,
            Some(Severity(4)),
            "ULog dropout".into(),
            format!("Logging gap: {} ms", m.duration_ms),
            "ULog O: no timestamp in record".into(),
        ),
        Message::Data(m) => {
            // This parser's flattened offsets include the leading msg_id bytes.
            let payload = m.data;
            if let Some(field) = &m.flattened_format.timestamp_field
                && usize::from(field.offset) + 8 <= payload.len()
                && let Some(time) = relative(field.parse_timestamp(payload), origin)
            {
                *anchor = Some(time);
            }
            data(builder, m, payload, order, origin);
        }
        _ => {}
    }
}
fn data(builder: &mut Builder, m: &DataMessage<'_>, payload: &[u8], order: usize, origin: u64) {
    let name = m.flattened_format.message_name();
    let channel = match name {
        "mavlink_log" => Channel::Messages,
        "log_message" => Channel::Console,
        "event" | "event_v0" => Channel::Events,
        _ => return,
    };
    let time = m
        .flattened_format
        .timestamp_field
        .as_ref()
        .filter(|f| usize::from(f.offset) + 8 <= payload.len())
        .and_then(|f| relative(f.parse_timestamp(payload), origin))
        .map_or(Timing::Unknown, Timing::Exact);
    let number = |field: &str| {
        m.flattened_format
            .get_field_parser::<u8>(field)
            .ok()
            .filter(|f| usize::from(f.offset()) < payload.len())
            .map(|f| f.parse(payload))
    };
    let severity = if channel == Channel::Events {
        number("log_levels").map(|v| Severity(v >> 4))
    } else {
        number("severity").map(Severity)
    };
    let content = if channel == Channel::Events {
        let id = m
            .flattened_format
            .get_field_parser::<u32>("id")
            .ok()
            .filter(|f| usize::from(f.offset()) + 4 <= payload.len())
            .map(|f| f.parse(payload));
        Content::Event {
            namespace: "ulog".into(),
            id,
        }
    } else {
        let bytes = m
            .flattened_format
            .fields
            .iter()
            .filter(|f| {
                f.flattened_field_name == "text" || f.flattened_field_name.starts_with("text[")
            })
            .filter_map(|f| payload.get(usize::from(f.offset)).copied())
            .take_while(|b| *b != 0)
            .collect::<Vec<_>>();
        if bytes.is_empty() {
            return;
        }
        Content::Message(String::from_utf8_lossy(&bytes).into_owned())
    };
    builder.push(
        1,
        order,
        time,
        channel,
        severity,
        format!("ULog {name}/{}", m.multi_id.value()),
        content,
        format!("Payload: {payload:02x?}"),
    );
}
