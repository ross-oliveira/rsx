use super::*;

/// Insertions never span lines. Store UTF-16 columns, as negotiated with clients.
pub(super) struct Document {
    pub source: String,
    pub rust: String,
    lines: HashMap<u64, Vec<(u64, u64)>>,
}
impl Document {
    pub fn new(source: &str) -> Self {
        let (rust, inserts) = rsx_core::project(source, "::rsx::rsx!{");
        let mut lines = HashMap::<_, Vec<_>>::new();
        let (mut row, mut col, mut previous) = (0u64, 0u64, 0);
        for (at, len) in inserts {
            for ch in source[previous..at].chars() {
                if ch == '\n' {
                    row += 1;
                    col = 0
                } else {
                    col += ch.len_utf16() as u64
                }
            }
            lines.entry(row).or_default().push((col, len as u64));
            previous = at;
        }
        Self {
            source: source.to_owned(),
            rust,
            lines,
        }
    }
    pub fn map(&self, p: &mut Value, to_rust: bool) {
        let (Some(line), Some(col)) = (p["line"].as_u64(), p["character"].as_u64()) else {
            return;
        };
        let Some(edits) = self.lines.get(&line) else {
            return;
        };
        let mut shift = 0;
        for &(at, len) in edits {
            if to_rust {
                if col < at {
                    break;
                }
                shift += len;
            } else {
                if col < at + shift {
                    break;
                }
                shift += len.min(col - at - shift);
            }
        }
        p["character"] = json!(if to_rust { col + shift } else { col - shift });
    }
}

// Locations can point into a different file, for example go-to-definition.
pub(super) fn translate(
    value: &mut Value,
    uri: &str,
    docs: &HashMap<String, Document>,
    to_rust: bool,
) {
    match value {
        Value::Object(o) => {
            let target = o
                .get("uri")
                .or_else(|| o.get("targetUri"))
                .and_then(Value::as_str)
                .unwrap_or(uri)
                .to_owned();
            if o.contains_key("line") && o.contains_key("character") {
                if let Some(doc) = docs.get(&target) {
                    doc.map(value, to_rust)
                }
            } else {
                for (key, child) in o {
                    if key == "data" {
                        continue;
                    }
                    let next = if key == "originSelectionRange" {
                        uri
                    } else if docs.contains_key(key) {
                        key
                    } else {
                        &target
                    };
                    translate(child, next, docs, to_rust);
                }
            }
        }
        Value::Array(items) => {
            for child in items {
                translate(child, uri, docs, to_rust)
            }
        }
        _ => {}
    }
}

#[test]
fn round_trip_with_astral_text_and_multiple_tags() {
    let doc = Document::new("fn f(){let crab=\"🦀\";let a=<A />; <B>{a}</B>}");
    for i in 0..=doc.source.encode_utf16().count() {
        let mut p = json!({"line":0,"character":i});
        doc.map(&mut p, true);
        doc.map(&mut p, false);
        assert_eq!(p["character"], i);
    }
}
