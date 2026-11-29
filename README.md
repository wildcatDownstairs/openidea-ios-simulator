# OpenIDEA iOS Simulator

English · [简体中文](https://github.com/wildcatDownstairs/openidea-ios-simulator/blob/main/README.zh-CN.md)

A live, interactive iOS Simulator in a right-side tool window of [OpenIDEA](https://github.com/l0ng-ai/openidea),
streamed by [serve-sim](https://github.com/EvanBacon/serve-sim). Community plugin for item F1 of
[l0ng-ai/openidea#6665](https://github.com/l0ng-ai/openidea/issues/6665).

- Pick a simulator (iOS runtimes from `xcrun simctl list devices available`), boot it or shut it down
- The live screen of the booted simulator, scaled to the window
- Click to tap, drag to swipe
- Home, Rotate (portrait → landscape left → upside down → landscape right), Screenshot and screen recording
  (saved where you choose, then shown in Finder)
- ⋯ menu with simulator actions (F2): open a URL or deep link, send a push payload (JSON file) to an installed app,
  set the location, light / dark appearance, a clean 9:41 status bar and back
- Open an app's data folder (F5): pick one of the simulator's installed apps, then reveal its sandbox in Finder or
  open it as a project in a new window
- macOS only: on other systems the window just says so
- An iPhone frame around the screen, fit / actual size / zoom, a rotation animation, the window's own top bar
  (`header = "none"`)

<img alt="The iOS Simulator tool window" src="https://raw.githubusercontent.com/wildcatDownstairs/openidea-ios-simulator/main/docs/screenshot.png" width="360">

## How it works

Live frames and touch input need Apple's private CoreSimulator framework: `simctl` can only take screenshots and
record to a file. The plugin contains no private-API code. It runs serve-sim, an open-source helper (Apache-2.0),
as an approved program and talks to it on `127.0.0.1`:

| Part                | How                                                                                                       |
| ------------------- | --------------------------------------------------------------------------------------------------------- |
| Start / stop helper | The page starts `serve-sim <udid>` in a PTY (web frame PTYs, API 1.3). OpenIDEA kills it when the tool window is unmounted, the project is switched or the window closes |
| Screen              | The page frames `http://127.0.0.1:<port>/helper/<udid>/stream.mjpeg` (`frames`, API 1.16)                  |
| Input               | A transparent layer over the frame turns pointer events into `begin` / `move` / `end` (coordinates 0..1); the plugin's code sends them to the helper's `/ws` as `0x03` frames, Home as `0x04`, rotate as `0x07` |
| Devices, actions    | The plugin's code runs `xcrun simctl` (command lines in [`src/simctl.rs`](src/simctl.rs), with tests) inside a task, so a call may take up to 60 s instead of 5 s |
| Recording           | `simctl io <udid> recordVideo` runs in the page's PTY; the stop button sends Ctrl+C (SIGINT), which writes the file |

Why the input goes through the plugin's code: a framed page has an opaque origin (`Origin: null`), and serve-sim
accepts WebSockets only from its own origin. Its own preview page can therefore be framed and shows the screen, but
cannot send input. A WebSocket opened by the plugin host (`WebSocket::connect`, API 1.6) sends no `Origin`, which
serve-sim allows for loopback clients.

Why serve-sim: it streams the framebuffer (zero-copy IOSurface → MJPEG), exposes a small documented input channel,
supports Xcode 27's Device Hub (with `serve-sim repair-input` when input stops working), and installs with npm.
[baguette](https://github.com/tddworks/baguette) (60 fps, multi-finger) is a good alternative but needs Xcode 26+
and its own client; [idb](https://github.com/facebook/idb) has no touch-move, so no swipes.

## Requirements

- macOS on Apple silicon, Xcode with an iOS simulator runtime
- Node.js 20+ and serve-sim (the plugin does not install it)
- OpenIDEA with plugin API 1.16 (0.1.55 or later)
- An open, trusted project (programs run in its root)

Capabilities, all optional and asked for at install:

| Capability          | Used for                                                 |
| ------------------- | -------------------------------------------------------- |
| `process:xcrun`     | `simctl`: devices, screenshot, recording, URL, push, location, appearance, status bar, apps and their data folders; `plutil` to read `listapps` |
| `process:open`      | `open -R`: show saved files and data folders in Finder   |
| `process:serve-sim` | the streaming helper                                     |
| `net:127.0.0.1`     | the framed stream, the screen size and the input socket |

## Install the helper

```bash
npm install -g serve-sim
```

Then allow `process:serve-sim` in Settings › Plugins (choose the executable there if OpenIDEA does not find it on
its `PATH`, e.g. with nvm). serve-sim takes the first free port from 3200; the plugin can show ports 3200–3203.

## Layout

```
plugin.toml        manifest
icon.svg           plugin icon (icon_dark.svg for dark themes)
icons/             tool window icon
web/index.html     the tool window page (no build step)
docs/              README screenshot (not in the package)
src/lib.rs         plugin code: messages from the page, dialogs, screen size, input socket
src/simctl.rs      simctl command lines and output parsing (unit tests)
Cargo.toml
```

## Build

```bash
cargo test
```

```bash
openidea-plugin build      # cargo build --release --target wasm32-wasip2 → dist/plugin.wasm, then check
```

## Debugging in the IDE

1. Check and link it with an `openidea-plugin` that supports API 1.16 (`cargo run -p ide-host --bin openidea-plugin --`
   in the OpenIDEA repository):

   ```bash
   openidea-plugin check .
   ```

   ```bash
   openidea-plugin link .
   ```

   `link` writes to the plugin directory of the released IDE by default; to link to the development build started
   by `pnpm dev:app` only, set `OPENIDEA_PLUGINS_DIR=<dev data directory>/plugins`.
2. Allow the capabilities in Settings › Plugins, open a project and the iOS Simulator tool window.
3. After changing the code, `openidea-plugin build`, then _Reload_ in Settings › Plugins.

## Release

```bash
openidea-plugin build
```

```bash
openidea-plugin pack . --key <publisher private key> --publisher wildcatdownstairs
```

Attach the resulting `wildcatdownstairs.ios-simulator-<version>.oiplugin` to a GitHub Release, then open a PR to
[openidea-plugins](https://github.com/l0ng-ai/openidea-plugins) that updates `[[versions]]`.

## Limitations

- **Private framework.** serve-sim drives CoreSimulator, SimulatorKit and IOSurface, which Apple does not document.
  A new Xcode can break streaming or input until serve-sim is updated; update it with `npm install -g serve-sim`.
- **Xcode 27.** Input goes through Device Hub. If taps stop arriving, run `serve-sim repair-input -d <udid>` (it
  restarts SpringBoard and closes running apps), then refresh the tool window. Keyboard input is not forwarded.
- MJPEG of the full framebuffer: a few hundred KB per frame, fine on loopback, not meant for remote projects
  (the helper and the simulator must be on the machine that runs OpenIDEA).
- One simulator at a time; one finger (no pinch). No keyboard input yet.
- serve-sim only knows the orientation it set itself: when the helper starts, the plugin turns the device to the
  orientation serve-sim reports (portrait), so the frame and the device agree.
- Ports 3200–3203 only (the frame origins are declared in the manifest).
- simctl can be slow while the Mac is under heavy load (seconds to minutes). An action that takes longer than 60 s is
  reported as timed out, although simctl may still apply it afterwards.
- Push needs a payload file; a payload with a `"Simulator Target Bundle"` key is sent to the app you pick anyway.

## Contact

Questions, bugs and suggestions: [GitHub Issues](https://github.com/wildcatDownstairs/openidea-ios-simulator/issues).

## License

[MIT](LICENSE)
