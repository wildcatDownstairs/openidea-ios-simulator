//! iOS Simulator for OpenIDEA. The page (web/index.html) starts serve-sim in a
//! PTY and frames its MJPEG stream; this code lists / boots / shuts down
//! simulators with `xcrun simctl`, reads the helper's screen size and forwards
//! the page's taps, swipes and buttons to the helper's input WebSocket.
//!
//! The socket is opened here, not by the page: the framed stream has an opaque
//! origin and serve-sim refuses WebSockets whose Origin is not its own, while a
//! host-owned socket sends no Origin at all.

use openidea_plugin::views::{View, ViewEvent, Viewport, Views};
use openidea_plugin::host::{self, WebSocket, WebSocketRequest};
use openidea_plugin::{Error, FileDialog, FileFilter, HttpRequest, Invocation, Plugin, Project, register_plugin};
use serde_json::{Value, json};

pub const VIEW: &str = "simulator";

/// serve-sim input frames: one tag byte, then JSON (see serve-sim's `handleHidMessage`).
const TAG_TOUCH: u8 = 0x03;
const TAG_BUTTON: u8 = 0x04;
const TAG_ORIENTATION: u8 = 0x07;

#[derive(Default)]
pub struct Simulator {
    socket: Option<(String, WebSocket)>,
}

impl Plugin for Simulator {
    fn run_command(&mut self, id: &str, _ctx: &Invocation, _arg: Option<&str>) -> Result<Option<String>, Error> {
        Err(Error::NotFound(id.into()))
    }
}

/// The iOS devices of `xcrun simctl list devices available --json`, booted first.
pub fn parse_devices(text: &str) -> Vec<Value> {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let mut out = Vec::new();
    for (runtime, list) in v["devices"].as_object().into_iter().flatten() {
        // com.apple.CoreSimulator.SimRuntime.iOS-27-0 → iOS 27.0
        let Some(rt) = runtime.rsplit('.').next().filter(|r| r.starts_with("iOS-")) else { continue };
        let rt = rt.replacen('-', " ", 1).replace('-', ".");
        for d in list.as_array().into_iter().flatten() {
            out.push(json!({ "udid": d["udid"], "name": d["name"], "state": d["state"], "runtime": rt }));
        }
    }
    // Booted first, then the newest runtime, then by name.
    // ponytail: runtimes compare as text ("iOS 9.0" > "iOS 27.0"); fine while only recent runtimes are installed.
    let key = |d: &Value, k: &str| d[k].as_str().unwrap_or_default().to_owned();
    out.sort_by(|a, b| {
        (a["state"] != "Booted")
            .cmp(&(b["state"] != "Booted"))
            .then(key(b, "runtime").cmp(&key(a, "runtime")))
            .then(key(a, "name").cmp(&key(b, "name")))
    });
    out
}

/// One input frame for the helper.
pub fn frame(tag: u8, body: &Value) -> Vec<u8> {
    let mut bytes = vec![tag];
    bytes.extend_from_slice(body.to_string().as_bytes());
    bytes
}

fn project(ctx: &Invocation) -> Result<Project, Error> {
    ctx.project().ok_or_else(|| Error::Invalid("open a project first".into()))
}

fn simctl(ctx: &Invocation, args: &[&str]) -> Result<String, Error> {
    let args: Vec<String> = ["simctl"].iter().chain(args).map(|s| s.to_string()).collect();
    let out = project(ctx)?.run_process("xcrun", &args, None)?;
    if out.status != Some(0) {
        return Err(Error::Failed(out.stderr.trim().to_owned()));
    }
    Ok(out.stdout)
}

fn str_of<'a>(m: &'a Value, key: &str) -> Result<&'a str, Error> {
    m[key].as_str().ok_or_else(|| Error::Invalid(format!("missing {key}")))
}

impl Simulator {
    fn post(msg: Value) {
        let _ = host::post_view_message(VIEW, &msg.to_string());
    }

    fn devices(ctx: &Invocation) -> Result<(), Error> {
        let text = simctl(ctx, &["list", "devices", "available", "--json"])?;
        Self::post(json!({ "op": "devices", "devices": parse_devices(&text) }));
        Ok(())
    }

    /// Sends one input frame, (re)opening the socket to `base` when needed.
    fn send(&mut self, ctx: &Invocation, base: &str, bytes: &[u8]) -> Result<(), Error> {
        let mut last = Error::Failed("the serve-sim input socket is not reachable".into());
        for _ in 0..2 {
            if self.socket.as_ref().is_none_or(|(b, _)| b != base) {
                let url = format!("{}/ws", base.replacen("http://", "ws://", 1));
                let ws = WebSocket::connect(&project(ctx)?, &WebSocketRequest { url, ..Default::default() })?;
                self.socket = Some((base.to_owned(), ws));
            }
            let (_, ws) = self.socket.as_ref().expect("socket");
            // ponytail: the helper's config broadcasts are dropped here (32 per
            // drain, the host's maximum) instead of through websocket-ready
            // events; a socket that overflowed or closed meanwhile is reopened.
            match ws.drain(32).and_then(|b| if b.closed { Err(Error::Failed("the serve-sim input socket closed".into())) } else { ws.send(bytes) }) {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
            self.socket = None;
        }
        Err(last)
    }

    fn on_message(&mut self, m: &Value, ctx: &Invocation) -> Result<(), Error> {
        match m["op"].as_str().unwrap_or_default() {
            "list" => Self::devices(ctx)?,
            "boot" | "shutdown" => {
                let op = str_of(m, "op")?;
                let udid = str_of(m, "udid")?;
                let result = simctl(ctx, &[op, udid]);
                Self::devices(ctx)?;
                result?;
            }
            // `base`: http://127.0.0.1:<port>/helper/<udid>
            "config" => {
                let base = str_of(m, "base")?;
                let res = host::fetch(&HttpRequest::get(&format!("{base}/config")))?;
                let config: Value = serde_json::from_slice(&res.body).unwrap_or(Value::Null);
                Self::post(json!({ "op": "config", "config": config }));
            }
            "touch" => {
                let body = json!({ "type": m["type"], "x": m["x"], "y": m["y"] });
                self.send(ctx, str_of(m, "base")?, &frame(TAG_TOUCH, &body))?;
            }
            "button" => {
                let body = json!({ "button": m["button"] });
                self.send(ctx, str_of(m, "base")?, &frame(TAG_BUTTON, &body))?;
            }
            "rotate" => {
                let body = json!({ "orientation": m["orientation"] });
                self.send(ctx, str_of(m, "base")?, &frame(TAG_ORIENTATION, &body))?;
            }
            "screenshot" => {
                let udid = str_of(m, "udid")?;
                let dialog = FileDialog {
                    save: true,
                    name: Some("Simulator Screenshot.png".into()),
                    filters: vec![FileFilter { name: "PNG".into(), extensions: vec!["png".into()] }],
                };
                if let Some(path) = host::pick_file("Save Screenshot", &dialog)? {
                    simctl(ctx, &["io", udid, "screenshot", &path])?;
                    Self::post(json!({ "op": "saved", "path": path }));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Views for Simulator {
    fn render(&mut self, _view: &str, _viewport: Option<Viewport>, _ctx: &Invocation) -> Result<View, Error> {
        // A web view: the page draws everything.
        Ok(View::message(""))
    }

    fn handle(&mut self, view: &str, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        let ViewEvent::Message(text) = event else { return Ok(()) };
        if view != VIEW {
            return Ok(());
        }
        let Ok(m) = serde_json::from_str::<Value>(&text) else { return Ok(()) };
        if let Err(e) = self.on_message(&m, ctx) {
            Self::post(json!({ "op": "error", "for": m["op"], "message": e.to_string() }));
        }
        Ok(())
    }
}

register_plugin!(Simulator, views);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_ios_only_booted_first() {
        let text = r#"{"devices":{
            "com.apple.CoreSimulator.SimRuntime.watchOS-12-0":[{"udid":"W","name":"Watch","state":"Shutdown"}],
            "com.apple.CoreSimulator.SimRuntime.iOS-26-0":[{"udid":"A","name":"iPhone 17","state":"Shutdown"}],
            "com.apple.CoreSimulator.SimRuntime.iOS-27-0":[{"udid":"B","name":"iPhone 18","state":"Shutdown"},
                                                          {"udid":"C","name":"iPad","state":"Booted"}]}}"#;
        let d = parse_devices(text);
        let udids: Vec<&str> = d.iter().map(|d| d["udid"].as_str().unwrap()).collect();
        assert_eq!(udids, ["C", "B", "A"]);
        assert_eq!(d[0]["runtime"], "iOS 27.0");
        assert!(parse_devices("not json").is_empty());
    }

    #[test]
    fn frames_are_tag_then_json() {
        assert_eq!(frame(TAG_BUTTON, &json!({ "button": "home" })), b"\x04{\"button\":\"home\"}");
    }
}
