use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

const MAX_OBJECT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub(crate) struct Scan {
    pub(crate) offset: u64,
    pub(crate) events: Vec<QuestEvent>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct QuestEvent {
    pub(crate) quest_id: String,
    pub(crate) status: &'static str,
    pub(crate) ts: i64,
}

pub(crate) fn read(path: &Path, offset: u64) -> io::Result<Scan> {
    let mut file = File::open(path)?;
    let len = file.seek(SeekFrom::End(0))?;
    let offset = if offset <= len { offset } else { 0 };
    file.seek(SeekFrom::Start(offset))?;
    scan(file, offset)
}

fn scan(mut reader: impl Read, mut position: u64) -> io::Result<Scan> {
    let mut output = Scan { offset: position, events: Vec::new() };
    let mut bytes = [0; 8192];
    let mut block = Vec::new();
    let mut depth = 0;
    let mut quoted = false;
    let mut escaped = false;
    let mut oversized = false;
    loop {
        let length = reader.read(&mut bytes)?;
        if length == 0 {
            return Ok(output);
        }
        for &byte in &bytes[..length] {
            position += 1;
            if depth == 0 && byte != b'{' {
                output.offset = position;
                continue;
            }
            if block.len() < MAX_OBJECT_BYTES {
                block.push(byte);
            } else {
                oversized = true;
            }
            if quoted {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    quoted = false;
                }
                continue;
            }
            match byte {
                b'"' => quoted = true,
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            // Advance only after a complete object. The next poll starts at an unfinished opening brace.
            if depth == 0 {
                if !oversized {
                    output.events.extend(parse_event(&block));
                }
                output.offset = position;
                block.clear();
                oversized = false;
            }
        }
    }
}

fn parse_event(block: &[u8]) -> Option<QuestEvent> {
    let object: Value = serde_json::from_str(&String::from_utf8_lossy(block)).ok()?;
    if object["type"] != "new_message" {
        return None;
    }
    let message = &object["message"];
    let status = match message["type"].as_f64()? {
        10.0 => "started",
        11.0 => "failed",
        12.0 => "completed",
        _ => return None,
    };
    let quest_id = message["templateId"].as_str()?.split(' ').next()?.to_owned();
    if quest_id.is_empty() {
        return None;
    }
    let ts = match &message["dt"] {
        Value::Null | Value::Bool(false) => 0,
        Value::Bool(true) => 1,
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().filter(|&value| value >= i64::MIN as f64 && value < i64::MAX as f64).map(|value| value as i64))?,
        Value::String(number) if number.is_empty() => 0,
        Value::String(number) => number.trim().parse().ok()?,
        _ => return None,
    };
    Some(QuestEvent { quest_id, status, ts })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consumes_only_complete_records_and_uses_raw_byte_offsets() {
        let mut bytes = b"\xff prefix {}\n".to_vec();
        bytes.extend_from_slice(br#"{"type":"new_message","message":{"type":10,"templateId":"first \"}","dt":41}}"#);
        let offset = bytes.len() + 1;
        bytes.extend_from_slice(b"\n");
        bytes.extend_from_slice(br#"{"type":"new_message","message":{"type":12,"templateId":"second","dt":"42"}"#);
        let first = scan(bytes.as_slice(), 0).unwrap();
        assert_eq!(first.offset, offset as u64);
        assert_eq!(first.events, [QuestEvent { quest_id: "first".into(), status: "started", ts: 41 }]);

        bytes.extend_from_slice(b"}\n");
        let second = scan(&bytes[offset..], first.offset).unwrap();
        assert_eq!(second.offset, bytes.len() as u64);
        assert_eq!(second.events, [QuestEvent { quest_id: "second".into(), status: "completed", ts: 42 }]);
    }

    #[test]
    fn starts_at_the_beginning_when_a_log_rotates() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let entry = br#"{"type":"new_message","message":{"type":11,"templateId":"third details"}}"#;
        std::fs::write(file.path(), entry).unwrap();
        let result = read(file.path(), 500).unwrap();
        assert_eq!(result.offset, entry.len() as u64);
        assert_eq!(result.events, [QuestEvent { quest_id: "third".into(), status: "failed", ts: 0 }]);
    }
}
