//! The development bridge: the window's commands over HTTP on this computer only, so the screens can be tried in a
//! browser against the real engine. It is an example, so it never ships.
//!
//!     cargo run -p transfer-engine --example bridge

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use transfer_engine::session::{problem, Session};

fn main() {
    let l = TcpListener::bind("127.0.0.1:4897").expect("port 4897 is free");
    println!("ready on 4897");
    let s = Arc::new(Session::default());
    for c in l.incoming().flatten() {
        let s = s.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(c);
            let (mut line, mut len, mut local) = (String::new(), 0, false);
            while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                let low = line.to_ascii_lowercase();
                if let Some(v) = low.strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
                // Only the development page may call, and only under a local name.
                local |= low.starts_with("host:") && (low.contains("localhost") || low.contains("127.0.0.1"));
                line.clear();
            }
            let mut b = vec![0; std::cmp::min(len, 1 << 24)];
            if !local || r.read_exact(&mut b).is_err() {
                return;
            }
            let v: serde_json::Value = serde_json::from_slice(&b).unwrap_or_default();
            let out = match s.call(v["cmd"].as_str().unwrap_or(""), v["args"].clone()) {
                Ok(r) => serde_json::json!({ "ok": true, "result": r }),
                Err(e) => serde_json::json!({ "ok": false, "error": problem(&e) }),
            }
            .to_string();
            drop(write!(r.get_mut(), "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()));
        });
    }
}
