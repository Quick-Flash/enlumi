use super::*;

#[test]
fn activity_ulog_preserves_history_console_and_truncated_prefix() {
    fn record(bytes: &mut Vec<u8>, kind: u8, payload: &[u8]) {
        bytes.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        bytes.push(kind);
        bytes.extend_from_slice(payload);
    }
    fn param(bytes: &mut Vec<u8>, value: f32) {
        let key = b"float GAIN";
        let mut p = vec![key.len() as u8];
        p.extend_from_slice(key);
        p.extend_from_slice(&value.to_le_bytes());
        record(bytes, b'P', &p);
    }
    let mut bytes = b"ULog\x01\x12\x35\x01".to_vec();
    bytes.extend_from_slice(&1_000_000_u64.to_le_bytes());
    record(&mut bytes, b'F', b"sample:uint64_t timestamp;float value;");
    record(
        &mut bytes,
        b'F',
        b"event:uint64_t timestamp;uint32_t id;uint8_t log_levels;",
    );
    param(&mut bytes, 1.);
    record(&mut bytes, b'A', b"\0\0\0sample");
    let mut data = 0_u16.to_le_bytes().to_vec();
    data.extend_from_slice(&2_000_000_u64.to_le_bytes());
    data.extend_from_slice(&0_f32.to_le_bytes());
    record(&mut bytes, b'D', &data);
    param(&mut bytes, 2.);
    param(&mut bytes, 2.);
    let mut message = vec![b'3'];
    message.extend_from_slice(&2_500_000_u64.to_le_bytes());
    message.extend_from_slice(b"driver error\nsecond line");
    record(&mut bytes, b'L', &message);
    record(&mut bytes, b'A', b"\0\x01\0event");
    let mut event = 1_u16.to_le_bytes().to_vec();
    event.extend_from_slice(&2_500_000_u64.to_le_bytes());
    event.extend_from_slice(&42_u32.to_le_bytes());
    event.push(0x46);
    record(&mut bytes, b'D', &event);
    bytes.extend_from_slice(&[100, 0, b'D', 0]);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("activity.ulg");
    std::fs::write(&path, bytes).unwrap();
    let log = crate::log::LogStore::read(&path).unwrap();
    let changes = log
        .activity
        .iter()
        .filter(|r| r.is_change())
        .collect::<Vec<_>>();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].timing, Timing::RecordPosition(1.));
    assert!(matches!(
        &changes[0].content,
        crate::activity::Content::Parameter {
            previous: Some(Value::Float32(1.)),
            value: Value::Float32(2.),
            ..
        }
    ));
    let message = log
        .activity
        .iter()
        .find(|r| r.channel == Channel::Console)
        .unwrap();
    assert_eq!(message.severity, Some(Severity(3)));
    assert!(message.text().contains("second line"));
    assert_eq!(message.timing, Timing::Exact(1.5));
    let event = log
        .activity
        .iter()
        .find(|r| r.channel == Channel::Events)
        .unwrap();
    assert_eq!(event.event_key().as_deref(), Some("ulog/42"));
    assert_eq!(event.severity, Some(Severity(4)));
    assert_eq!(log.duration, 1.5);
    assert!(!log.warnings.is_empty());
}
#[test]
fn activity_ulog_topic_provenance_separates_mavlink_messages_from_console() {
    use px4_ulog::stream_parser::model::{
        FlattenedField, FlattenedFieldType as F, FlattenedFormat, MultiId,
    };
    let fields = vec![
        FlattenedField {
            flattened_field_name: "timestamp".into(),
            field_type: F::UInt64,
            offset: 2,
        },
        FlattenedField {
            flattened_field_name: "severity".into(),
            field_type: F::UInt8,
            offset: 10,
        },
        FlattenedField {
            flattened_field_name: "text[0]".into(),
            field_type: F::Char,
            offset: 11,
        },
        FlattenedField {
            flattened_field_name: "text[1]".into(),
            field_type: F::Char,
            offset: 12,
        },
    ];
    let mut raw = vec![0, 0];
    raw.extend_from_slice(&2_000_000_u64.to_le_bytes());
    raw.extend_from_slice(&[4, b'O', b'K']);
    let format = FlattenedFormat::new("mavlink_log".into(), fields, 13).unwrap();
    let data = DataMessage {
        msg_id: 0,
        multi_id: MultiId::new(0),
        flattened_format: &format,
        data: &raw,
    };
    let mut b = Builder::default();
    ingest(&mut b, &Message::Data(&data), 1, 1_000_000, &mut None);
    assert_eq!(b.records[0].channel, Channel::Messages);
    assert_eq!(b.records[0].text(), "OK");
    assert_eq!(b.records[0].timing, Timing::Exact(1.));
}
