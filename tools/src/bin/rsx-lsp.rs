//! Present bare markup to rust-analyzer as an in-memory Rust module.
#[path = "rsx-lsp/positions.rs"]
mod positions;
use positions::{Document, translate};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

fn read(mut stream: impl BufRead, from_client: bool, tx: mpsc::Sender<(bool, Option<Value>)>) {
    let mut line = String::new();
    loop {
        let mut length = None;
        loop {
            line.clear();
            if !matches!(stream.read_line(&mut line),Ok(n) if n>0) {
                let _ = tx.send((from_client, None));
                return;
            }
            if line.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':')
                && k.eq_ignore_ascii_case("Content-Length")
            {
                length = v.trim().parse::<usize>().ok()
            }
        }
        let Some(len) = length else { continue };
        let mut data = vec![0; len];
        if stream.read_exact(&mut data).is_err() {
            let _ = tx.send((from_client, None));
            return;
        }
        if let Ok(msg) = serde_json::from_slice(&data)
            && tx.send((from_client, Some(msg))).is_err()
        {
            return;
        }
    }
}
fn send(to: &mut impl Write, msg: &Value) -> io::Result<()> {
    let s = msg.to_string();
    write!(to, "Content-Length: {}\r\n\r\n{}", s.len(), s)?;
    to.flush()
}
fn position(s: &str, index: usize) -> Value {
    let before = &s[..index];
    json!({"line":before.bytes().filter(|&b|b==b'\n').count(),"character":before.rsplit('\n').next().unwrap().encode_utf16().count()})
}
fn offset(s: &str, pos: &Value) -> Option<usize> {
    let line = pos["line"].as_u64()? as usize;
    let start = if line == 0 {
        0
    } else {
        s.match_indices('\n').nth(line - 1)?.0 + 1
    };
    let mut units = pos["character"].as_u64()? as usize;
    for (i, c) in s[start..].char_indices() {
        if units == 0 {
            return Some(start + i);
        }
        if c == '\n' {
            return None;
        }
        units = units.checked_sub(c.len_utf16())?;
    }
    (units == 0).then_some(s.len())
}
fn diagnostics(src: &str) -> Vec<Value> {
    rsx_core::diagnostics(src)
        .into_iter()
        .map(|(r, msg)| {
            json!({
                "range":{"start":position(src,r.start),"end":position(src,r.end)},
                "severity":1,"source":"rsx","message":msg
            })
        })
        .collect()
}
fn main() -> io::Result<()> {
    let mut ra = Command::new(
        std::env::var_os("RSX_RUST_ANALYZER").unwrap_or_else(|| "rust-analyzer".into()),
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .spawn()?;
    let mut upstream = ra.stdin.take().unwrap();
    let rx_stream = ra.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let client = tx.clone();
    thread::spawn(move || read(io::stdin().lock(), true, client));
    thread::spawn(move || read(io::BufReader::new(rx_stream), false, tx));
    let mut editor = io::stdout().lock();
    let mut docs = HashMap::<String, Document>::new();
    let mut requests = HashMap::<Value, String>::new();
    let mut errors = HashMap::<String, Vec<Value>>::new();
    let mut pending = HashMap::<Value, Vec<Value>>::new();
    let mut init = None;
    let mut closing_hovers = std::collections::HashSet::new();
    let mut shutting_down = false;
    while let Ok((client, Some(mut msg))) = rx.recv() {
        if !client {
            if init.as_ref() == msg.get("id") && init.is_some() && msg.get("result").is_some() {
                let caps = &mut msg["result"]["capabilities"];
                // Delta-encoded tokens refer to the projected text. Use the
                // editor grammar for highlighting the original document.
                caps.as_object_mut()
                    .unwrap()
                    .remove("semanticTokensProvider");
                caps["documentFormattingProvider"] = json!(true);
                caps["documentRangeFormattingProvider"] = json!(false);
                caps["textDocumentSync"]["change"] = json!(1);
                if let Some(triggers) =
                    caps["completionProvider"]["triggerCharacters"].as_array_mut()
                {
                    triggers.push(json!("<"))
                }
                init = None;
            }
            if msg.get("method").is_none() {
                if let Some(uri) = requests.remove(&msg["id"])
                    && let Some(result) = msg.get_mut("result")
                {
                    translate(result, &uri, &docs, false);
                }
                if closing_hovers.remove(&msg["id"])
                    && let Some(hover) = msg.get_mut("result").and_then(Value::as_object_mut)
                {
                    // The expansion points at the opening tag. Let the editor
                    // highlight the closing identifier under the pointer.
                    hover.remove("range");
                }
                if let Some(local) = pending.remove(&msg["id"])
                    && msg.get("error").is_none()
                {
                    let result = &mut msg["result"];
                    if result.is_null() {
                        *result = json!([])
                    }
                    let items = if result.is_array() {
                        result.as_array_mut()
                    } else {
                        result["items"].as_array_mut()
                    };
                    if let Some(items) = items {
                        for item in local {
                            if !items.iter().any(|v| v["label"] == item["label"]) {
                                items.push(item)
                            }
                        }
                    }
                }
            }
            if msg["method"] == "textDocument/publishDiagnostics" {
                translate(&mut msg["params"], "", &docs, false);
                let uri = msg["params"]["uri"].as_str().unwrap_or("");
                if let Some(extra) = errors.get(uri)
                    && let Some(list) = msg["params"]["diagnostics"].as_array_mut()
                {
                    list.extend(extra.clone());
                }
            }
            send(&mut editor, &msg)?;
            continue;
        }
        let uri = msg["params"]["textDocument"]["uri"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let id = msg["id"].clone();
        let method = msg["method"].as_str().unwrap_or("").to_owned();
        if shutting_down && !method.is_empty() && method != "exit" {
            if !id.is_null() {
                send(&mut editor, &json!({"jsonrpc":"2.0","id":id,"result":null}))?;
            }
            continue;
        }
        if !uri.is_empty() && !id.is_null() && method != "textDocument/formatting" {
            translate(&mut msg["params"], &uri, &docs, true);
            requests.insert(id.clone(), uri.clone());
        }
        match method.as_str() {
            "shutdown" => shutting_down = true,
            "initialize" => {
                init = Some(id.clone());
                let cfg = &mut msg["params"]["initializationOptions"]["cargo"]["cfgs"];
                if cfg.is_null() {
                    *cfg = json!([])
                }
                if let Some(flags) = cfg.as_array_mut() {
                    flags.push(json!("rust_analyzer"))
                }

                msg["params"]["capabilities"]["general"]["positionEncodings"] = json!(["utf-16"]);
            }
            "textDocument/didOpen" | "textDocument/didChange" => {
                let text = if method.ends_with("Open") {
                    msg["params"]["textDocument"]["languageId"] = json!("rust");
                    &msg["params"]["textDocument"]["text"]
                } else {
                    &msg["params"]["contentChanges"][0]["text"]
                };
                if let Some(s) = text.as_str() {
                    let doc = Document::new(s);
                    let mut extra = diagnostics(&doc.rust);
                    for d in &mut extra {
                        doc.map(&mut d["range"]["start"], false);
                        doc.map(&mut d["range"]["end"], false);
                    }
                    let body = if method.ends_with("Open") {
                        &mut msg["params"]["textDocument"]["text"]
                    } else {
                        &mut msg["params"]["contentChanges"][0]["text"]
                    };
                    *body = json!(doc.rust);
                    if !extra.is_empty() || errors.contains_key(&uri) {
                        send(
                            &mut editor,
                            &json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":uri,"diagnostics":extra}}),
                        )?;
                    }
                    if extra.is_empty() {
                        errors.remove(&uri);
                    } else {
                        errors.insert(uri.clone(), extra);
                    }
                    docs.insert(uri.clone(), doc);
                }
            }
            "textDocument/didClose" => {
                docs.remove(&uri);
                errors.remove(&uri);
            }
            "textDocument/formatting" => {
                let response = match docs.get(&uri) {
                    Some(doc) => match rsx_core::format(&doc.source) {
                        Ok(new) => {
                            let src = &doc.source;
                            let edits = if *src == new {
                                vec![]
                            } else {
                                vec![
                                    json!({"range":{"start":position(src,0),"end":position(src,src.len())},"newText":new}),
                                ]
                            };
                            json!({"jsonrpc":"2.0","id":id,"result":edits})
                        }
                        Err(e) => {
                            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32603,"message":e}})
                        }
                    },
                    None => json!({"jsonrpc":"2.0","id":id,"result":[]}),
                };
                send(&mut editor, &response)?;
                continue;
            }
            "textDocument/hover" | "textDocument/definition" | "textDocument/completion" => {
                if let Some(src) = docs.get(&uri).map(|d| &d.rust)
                    && let Some(pos) = offset(src, &msg["params"]["position"])
                {
                    if method.ends_with("completion") {
                        let items: Vec<_> = rsx_core::completions(src, pos)
                            .into_iter()
                            .map(|(label, detail)| json!({"label":label,"detail":detail}))
                            .collect();
                        if !items.is_empty() {
                            pending.insert(id.clone(), items);
                        }
                    } else if let Some(open) = rsx_core::opening_tag(src, pos) {
                        if method.ends_with("hover") {
                            closing_hovers.insert(id.clone());
                        }
                        msg["params"]["position"] = position(src, open);
                    }
                }
            }
            _ => {}
        }
        send(&mut upstream, &msg)?;
        if method == "exit" {
            break;
        }
    }
    drop(upstream);
    let _ = ra.wait();
    Ok(())
}

#[test]
fn utf16_positions() {
    let s = "a\n🦀é";
    for i in [0, 1, 2, 6, 8] {
        assert_eq!(offset(s, &position(s, i)), Some(i))
    }
}
