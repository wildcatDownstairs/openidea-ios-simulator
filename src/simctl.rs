//! `xcrun simctl` command lines and output parsing. Pure functions: the
//! plugin runs what they return, the tests check them without a simulator.

use serde_json::{Value, json};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// `xcrun` arguments for each simulator action (F2, F5 of l0ng-ai/openidea#6665).
pub fn list_devices() -> Vec<String> {
    args(&["simctl", "list", "devices", "available", "--json"])
}

pub fn power(op: &str, udid: &str) -> Vec<String> {
    args(&["simctl", op, udid])
}

pub fn screenshot(udid: &str, path: &str) -> Vec<String> {
    args(&["simctl", "io", udid, "screenshot", path])
}

/// Runs until SIGINT, which finalises the file.
pub fn record_video(udid: &str, path: &str) -> Vec<String> {
    args(&["simctl", "io", udid, "recordVideo", "--codec=h264", "--force", path])
}

pub fn open_url(udid: &str, url: &str) -> Vec<String> {
    args(&["simctl", "openurl", udid, url])
}

pub fn push(udid: &str, bundle_id: &str, payload_file: &str) -> Vec<String> {
    args(&["simctl", "push", udid, bundle_id, payload_file])
}

pub fn set_location(udid: &str, lat: f64, lon: f64) -> Vec<String> {
    let at = format!("{lat},{lon}");
    args(&["simctl", "location", udid, "set", &at])
}

/// `mode`: `light` or `dark`.
pub fn appearance(udid: &str, mode: &str) -> Vec<String> {
    args(&["simctl", "ui", udid, "appearance", mode])
}

/// The classic marketing status bar: 9:41, full battery and bars.
pub fn status_bar_override(udid: &str) -> Vec<String> {
    args(&[
        "simctl", "status_bar", udid, "override", "--time", "9:41", "--dataNetwork", "wifi", "--wifiMode", "active",
        "--wifiBars", "3", "--cellularMode", "active", "--cellularBars", "4", "--batteryState", "charged",
        "--batteryLevel", "100",
    ])
}

pub fn status_bar_clear(udid: &str) -> Vec<String> {
    args(&["simctl", "status_bar", udid, "clear"])
}

pub fn list_apps(udid: &str) -> Vec<String> {
    args(&["simctl", "listapps", udid])
}

/// `listapps` prints an old-style plist; plutil turns stdin into JSON.
pub fn plist_to_json() -> Vec<String> {
    args(&["plutil", "-convert", "json", "-o", "-", "-"])
}

pub fn app_container(udid: &str, bundle_id: &str) -> Vec<String> {
    args(&["simctl", "get_app_container", udid, bundle_id, "data"])
}

/// "lat,lon" (spaces allowed) within the valid ranges.
pub fn parse_location(text: &str) -> Option<(f64, f64)> {
    let (lat, lon) = text.split_once(',')?;
    let (lat, lon) = (lat.trim().parse::<f64>().ok()?, lon.trim().parse::<f64>().ok()?);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
}

/// User-installed apps of `listapps` (as JSON): `[{ id, name }]`, sorted by name.
pub fn parse_user_apps(json_text: &str) -> Vec<Value> {
    let Ok(Value::Object(apps)) = serde_json::from_str::<Value>(json_text) else { return Vec::new() };
    let mut out: Vec<Value> = apps
        .iter()
        .filter(|(_, a)| a["ApplicationType"] == "User")
        .map(|(id, a)| {
            let name = a["CFBundleDisplayName"].as_str().or(a["CFBundleName"].as_str()).unwrap_or(id);
            json!({ "id": id, "name": name })
        })
        .collect();
    out.sort_by_key(|a| a["name"].as_str().unwrap_or_default().to_lowercase());
    out
}

/// Only http(s) and app deep links (`scheme:…`); no spaces or control characters.
pub fn valid_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else { return false };
    !rest.is_empty()
        && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines() {
        assert_eq!(screenshot("U", "/t/a.png").join(" "), "simctl io U screenshot /t/a.png");
        assert_eq!(record_video("U", "/t/a.mp4").join(" "), "simctl io U recordVideo --codec=h264 --force /t/a.mp4");
        assert_eq!(open_url("U", "myapp://x?y=1").join(" "), "simctl openurl U myapp://x?y=1");
        assert_eq!(push("U", "com.a", "/p.json").join(" "), "simctl push U com.a /p.json");
        assert_eq!(set_location("U", 37.3349, -122.009).join(" "), "simctl location U set 37.3349,-122.009");
        assert_eq!(appearance("U", "dark").join(" "), "simctl ui U appearance dark");
        assert!(status_bar_override("U").join(" ").starts_with("simctl status_bar U override --time 9:41 "));
        assert_eq!(status_bar_clear("U").join(" "), "simctl status_bar U clear");
        assert_eq!(app_container("U", "com.a").join(" "), "simctl get_app_container U com.a data");
        // A path with spaces stays one argument.
        assert_eq!(screenshot("U", "/a b/c.png")[4], "/a b/c.png");
    }

    #[test]
    fn locations() {
        assert_eq!(parse_location(" 37.3349, -122.009 "), Some((37.3349, -122.009)));
        assert_eq!(parse_location("91,0"), None);
        assert_eq!(parse_location("0,181"), None);
        assert_eq!(parse_location("abc"), None);
        assert_eq!(parse_location("1,2,3"), None);
    }

    #[test]
    fn user_apps_only_sorted() {
        let text = r#"{"com.apple.Maps":{"ApplicationType":"System","CFBundleDisplayName":"Maps"},
            "dev.b":{"ApplicationType":"User","CFBundleName":"beta"},
            "dev.a":{"ApplicationType":"User","CFBundleDisplayName":"Alpha"},
            "dev.c":{"ApplicationType":"User"}}"#;
        let apps = parse_user_apps(text);
        let ids: Vec<&str> = apps.iter().map(|a| a["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["dev.a", "dev.b", "dev.c"]);
        assert!(parse_user_apps("nope").is_empty());
    }

    #[test]
    fn urls() {
        assert!(valid_url("https://example.com/a?b=1"));
        assert!(valid_url("myapp://item/42"));
        assert!(!valid_url("no scheme"));
        assert!(!valid_url("https://a b"));
        assert!(!valid_url("-x:y"));
        assert!(!valid_url("https:"));
    }
}
