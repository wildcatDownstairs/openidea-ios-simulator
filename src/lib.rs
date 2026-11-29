//! iOS Simulator for OpenIDEA. The page (web/index.html) starts serve-sim (and
//! screen recordings) in a PTY and frames its MJPEG stream; this code runs `xcrun simctl` (devices,
//! simulator actions, app data folders — command lines in [`simctl`]), reads
//! the helper's screen size and forwards the page's taps, swipes and buttons
//! to the helper's input WebSocket.
//!
//! The socket is opened here, not by the page: the framed stream has an opaque
//! origin and serve-sim refuses WebSockets whose Origin is not its own, while a
//! host-owned socket sends no Origin at all.

pub mod simctl;

use openidea_plugin::host::{self, WebSocket, WebSocketRequest};
use openidea_plugin::views::{View, ViewEvent, Viewport, Views};
use openidea_plugin::{Error, FileDialog, FileFilter, HttpRequest, Invocation, PickItem, Plugin, Project, register_plugin};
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

/// Runs an approved program in the project root. simctl can take several seconds while
/// the simulator is busy, so each call opens a task: the call may then run 60 s, not 5 s.
fn run(ctx: &Invocation, program: &str, args: &[String], stdin: Option<&str>) -> Result<String, Error> {
    let _task = host::begin_task("iOS Simulator", false);
    let out = project(ctx)?.run_process(program, args, stdin)?;
    if out.status != Some(0) {
        let err = out.stderr.trim();
        return Err(Error::Failed(if err.is_empty() { format!("{program} failed") } else { err.to_owned() }));
    }
    Ok(out.stdout)
}

fn xcrun(ctx: &Invocation, args: &[String]) -> Result<String, Error> {
    run(ctx, "xcrun", args, None)
}

fn str_of<'a>(m: &'a Value, key: &str) -> Result<&'a str, Error> {
    m[key].as_str().ok_or_else(|| Error::Invalid(format!("missing {key}")))
}

fn save_dialog(title: &str, name: &str, kind: &str, ext: &str) -> Result<Option<String>, Error> {
    let filters = vec![FileFilter { name: kind.into(), extensions: vec![ext.into()] }];
    host::pick_file(title, &FileDialog { save: true, name: Some(name.into()), filters })
}

/// Shows `path` in Finder (`process:open`).
fn reveal(ctx: &Invocation, path: &str) -> Result<(), Error> {
    run(ctx, "open", &["-R".into(), path.into()], None).map(drop)
}

/// The simulator actions offered by the ⋯ menu.
const ACTIONS: &[(&str, &str, &str)] = &[
    ("openurl", "Open URL…", "A web page or an app's deep link"),
    ("push", "Send Push Notification…", "A JSON payload file to an installed app"),
    ("location", "Set Location…", "Latitude, longitude"),
    ("light", "Light Appearance", "System appearance: light"),
    ("dark", "Dark Appearance", "System appearance: dark"),
    ("statusbar", "Clean Status Bar", "9:41, full battery and bars"),
    ("statusbar-clear", "Reset Status Bar", "Back to the live status bar"),
    ("container", "Open App Data Folder…", "The sandbox of an installed app"),
];

impl Simulator {
    fn post(msg: Value) {
        let _ = host::post_view_message(VIEW, &msg.to_string());
    }

    fn note(text: &str) {
        Self::post(json!({ "op": "note", "text": text }));
    }

    fn devices(ctx: &Invocation) -> Result<(), Error> {
        let text = xcrun(ctx, &simctl::list_devices())?;
        Self::post(json!({ "op": "devices", "devices": parse_devices(&text) }));
        Ok(())
    }

    /// Picks one of the simulator's user-installed apps.
    fn pick_app(ctx: &Invocation, udid: &str, title: &str) -> Result<Option<String>, Error> {
        let plist = xcrun(ctx, &simctl::list_apps(udid))?;
        let json = run(ctx, "xcrun", &simctl::plist_to_json(), Some(&plist))?;
        let apps = simctl::parse_user_apps(&json);
        if apps.is_empty() {
            return Err(Error::NotFound("no apps installed on this simulator (only system apps)".into()));
        }
        let items: Vec<PickItem> = apps
            .iter()
            .map(|a| {
                let id = a["id"].as_str().unwrap_or_default();
                PickItem::new(id, a["name"].as_str().unwrap_or(id)).description(id)
            })
            .collect();
        host::pick(title, &items)
    }

    fn action(ctx: &Invocation, udid: &str, action: &str) -> Result<(), Error> {
        match action {
            "openurl" => {
                let Some(url) = host::input("Open URL in the simulator", Some("https://"))? else { return Ok(()) };
                let url = url.trim();
                if !simctl::valid_url(url) {
                    return Err(Error::Invalid(format!("not a URL: {url}")));
                }
                xcrun(ctx, &simctl::open_url(udid, url))?;
            }
            "push" => {
                let Some(app) = Self::pick_app(ctx, udid, "Send a push notification to")? else { return Ok(()) };
                let dialog = FileDialog {
                    save: false,
                    name: None,
                    filters: vec![FileFilter { name: "APNs payload".into(), extensions: vec!["json".into(), "apns".into()] }],
                };
                let Some(file) = host::pick_file("Push payload (JSON)", &dialog)? else { return Ok(()) };
                xcrun(ctx, &simctl::push(udid, &app, &file))?;
                Self::note(&format!("Push sent to {app}"));
            }
            "location" => {
                let Some(text) = host::input("Location: latitude, longitude", Some("37.3349, -122.0090"))? else {
                    return Ok(());
                };
                let (lat, lon) = simctl::parse_location(&text)
                    .ok_or_else(|| Error::Invalid(format!("expected \"latitude, longitude\", got {text}")))?;
                xcrun(ctx, &simctl::set_location(udid, lat, lon))?;
                Self::note(&format!("Location set to {lat}, {lon}"));
            }
            "light" | "dark" => {
                xcrun(ctx, &simctl::appearance(udid, action))?;
                Self::note(&format!("Appearance: {action}"));
            }
            "statusbar" => xcrun(ctx, &simctl::status_bar_override(udid)).map(drop)?,
            "statusbar-clear" => xcrun(ctx, &simctl::status_bar_clear(udid)).map(drop)?,
            "container" => {
                let Some(app) = Self::pick_app(ctx, udid, "Open the data folder of")? else { return Ok(()) };
                let path = xcrun(ctx, &simctl::app_container(udid, &app))?.trim().to_owned();
                let how =
                    [PickItem::new("reveal", "Reveal in Finder"), PickItem::new("project", "Open as Project in a New Window")];
                match host::pick(&path, &how)?.as_deref() {
                    Some("reveal") => reveal(ctx, &path)?,
                    Some("project") => host::open_project(&path, true)?,
                    _ => {}
                }
            }
            other => return Err(Error::NotFound(other.into())),
        }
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
            match ws.drain(32).and_then(|b| {
                if b.closed { Err(Error::Failed("the serve-sim input socket closed".into())) } else { ws.send(bytes) }
            }) {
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
                let result = xcrun(ctx, &simctl::power(str_of(m, "op")?, str_of(m, "udid")?));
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
                if let Some(path) = save_dialog("Save Screenshot", "Simulator Screenshot.png", "PNG", "png")? {
                    xcrun(ctx, &simctl::screenshot(udid, &path))?;
                    Self::saved(ctx, &path);
                }
            }
            // The page runs the recording in a PTY (it stops with Ctrl+C); this only picks the file.
            "record" => {
                let udid = str_of(m, "udid")?;
                if let Some(path) = save_dialog("Save Recording", "Simulator Recording.mp4", "MPEG-4 video", "mp4")? {
                    Self::post(json!({ "op": "record", "path": path, "program": "xcrun", "args": simctl::record_video(udid, &path) }));
                }
            }
            "saved" => Self::saved(ctx, str_of(m, "path")?),
            "actions" => {
                let udid = str_of(m, "udid")?;
                let items: Vec<PickItem> = ACTIONS.iter().map(|(k, l, d)| PickItem::new(k, l).description(d)).collect();
                if let Some(action) = host::pick("Simulator", &items)? {
                    Self::action(ctx, udid, &action)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Reveals a saved file in Finder, or names it when `process:open` isn't granted.
    fn saved(ctx: &Invocation, path: &str) {
        if reveal(ctx, path).is_err() {
            Self::note(&format!("Saved: {path}"));
        }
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
