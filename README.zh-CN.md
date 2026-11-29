# OpenIDEA iOS Simulator

[English](https://github.com/wildcatDownstairs/openidea-ios-simulator/blob/main/README.md) · 简体中文

在 [OpenIDEA](https://github.com/l0ng-ai/openidea) 右侧工具窗口里显示可交互的 iOS 模拟器实时画面，由
[serve-sim](https://github.com/EvanBacon/serve-sim) 推流。对应 [l0ng-ai/openidea#6665](https://github.com/l0ng-ai/openidea/issues/6665)
的 F1 项，以社区插件形式提供。

- 选择模拟器（来自 `xcrun simctl list devices available` 的 iOS 运行时），启动或关闭
- 已启动模拟器的实时画面，按窗口大小缩放
- 点击即轻点，拖动即滑动
- 主屏幕、旋转（竖屏 → 向左横屏 → 倒置 → 向右横屏）、截图和录屏（保存到你选择的位置，然后在 Finder 中显示）
- ⋯ 菜单里的模拟器操作（F2）：打开网址或 deep link、给已安装的 App 发推送（JSON 文件）、设置定位、浅色 / 深色外观、
  9:41 的干净状态栏及还原
- 打开 App 的数据目录（F5）：从模拟器已安装的 App 里选一个，在 Finder 中显示它的沙盒，或作为项目在新窗口打开
- 仅 macOS：其他系统上窗口只显示一行说明
- 画面外画 iPhone 边框，支持适应窗口 / 实际大小 / 缩放、旋转动画，用页面自己的顶栏（`header = "none"`）

<img alt="iOS Simulator 工具窗口" src="https://raw.githubusercontent.com/wildcatDownstairs/openidea-ios-simulator/main/docs/screenshot.png" width="360">

## 工作方式

实时画面和触摸输入需要 Apple 的私有框架 CoreSimulator：`simctl` 只能截图和录屏到文件。插件本身不含私有 API 代码，
而是把开源工具 serve-sim（Apache-2.0）作为已批准的程序运行，在 `127.0.0.1` 上和它通信：

| 部分              | 做法                                                                                                         |
| ----------------- | ------------------------------------------------------------------------------------------------------------ |
| 启动 / 结束 helper | 页面在 PTY 里启动 `serve-sim <udid>`（网页 PTY，API 1.3）。工具窗口卸载、切换项目或关闭窗口时，OpenIDEA 会结束它 |
| 画面              | 页面用 frame 嵌入 `http://127.0.0.1:<端口>/helper/<udid>/stream.mjpeg`（`frames`，API 1.16）                   |
| 输入              | frame 上覆盖一层透明层，把指针事件转成 `begin` / `move` / `end`（坐标 0..1），由插件代码以 `0x03` 帧发到 helper 的 `/ws`；主屏幕是 `0x04`，旋转是 `0x07` |
| 设备、各项操作    | 插件代码在后台任务里运行 `xcrun simctl`（命令行在 [`src/simctl.rs`](src/simctl.rs)，有单元测试），单次调用最长可到 60 秒，而不是 5 秒 |
| 录屏              | `simctl io <udid> recordVideo` 在页面的 PTY 里运行；停止按钮发送 Ctrl+C（SIGINT），simctl 随后写完文件         |

输入为什么走插件代码：被嵌入的页面是 opaque origin（`Origin: null`），而 serve-sim 只接受同源的 WebSocket。
所以它自带的预览页嵌进来能看到画面，但发不了输入。插件宿主打开的 WebSocket（`WebSocket::connect`，API 1.6）
不带 `Origin`，serve-sim 对本机客户端放行。

为什么选 serve-sim：它直接推流 framebuffer（IOSurface 零拷贝 → MJPEG），输入通道小而清楚，支持 Xcode 27 的
Device Hub（输入失效时有 `serve-sim repair-input`），用 npm 安装。[baguette](https://github.com/tddworks/baguette)
（60 fps、多指）也可以，但需要 Xcode 26+ 和它自己的客户端；[idb](https://github.com/facebook/idb) 没有触摸移动，无法滑动。

## 环境要求

- Apple 芯片的 macOS，装好 Xcode 和 iOS 模拟器运行时
- Node.js 20+ 和 serve-sim（插件不负责安装）
- 支持插件 API 1.16 的 OpenIDEA（0.1.55 及以后）
- 打开一个已信任的项目（程序在项目根目录运行）

权限都是可选的，安装时询问：

| 权限                | 用途                                       |
| ------------------- | ------------------------------------------ |
| `process:xcrun`     | `simctl`：设备、截图、录屏、网址、推送、定位、外观、状态栏、App 列表和数据目录；`plutil` 读取 `listapps` 输出 |
| `process:open`      | `open -R`：在 Finder 中显示保存的文件和数据目录 |
| `process:serve-sim` | 推流 helper                                 |
| `net:127.0.0.1`     | 嵌入的画面、屏幕尺寸和输入 socket           |

## 安装 helper

```bash
npm install -g serve-sim
```

然后在 Settings › Plugins 里允许 `process:serve-sim`（如果 OpenIDEA 在它的 `PATH` 里找不到，比如用 nvm 安装的，
可以在那里选择可执行文件）。serve-sim 从 3200 起找空闲端口；插件能显示 3200–3203。

## 目录结构

```
plugin.toml        清单
icon.svg           插件图标（深色主题用 icon_dark.svg）
icons/             工具窗口图标
web/index.html     工具窗口页面（无需构建）
docs/              README 截图（不进插件包）
src/lib.rs         插件代码：页面消息、对话框、屏幕尺寸、输入 socket
src/simctl.rs      simctl 命令行拼装与输出解析（单元测试）
Cargo.toml
```

## 构建

```bash
cargo test
```

```bash
openidea-plugin build      # cargo build --release --target wasm32-wasip2 → dist/plugin.wasm，然后 check
```

## 在 IDE 里调试

1. 用支持 API 1.16 的 `openidea-plugin`（在 OpenIDEA 仓库里 `cargo run -p ide-host --bin openidea-plugin --`）检查并链接：

   ```bash
   openidea-plugin check .
   ```

   ```bash
   openidea-plugin link .
   ```

   `link` 默认写到正式版 IDE 的插件目录；只想链接到 `pnpm dev:app` 启动的开发版，设置
   `OPENIDEA_PLUGINS_DIR=<开发版数据目录>/plugins`。
2. 在 Settings › Plugins 里允许权限，打开一个项目和 iOS Simulator 工具窗口。
3. 改完代码后 `openidea-plugin build`，再在 Settings › Plugins 里点 _Reload_。

## 发布

```bash
openidea-plugin build
```

```bash
openidea-plugin pack . --key <发布者私钥> --publisher wildcatdownstairs
```

把生成的 `wildcatdownstairs.ios-simulator-<版本>.oiplugin` 附到 GitHub Release，再向
[openidea-plugins](https://github.com/l0ng-ai/openidea-plugins) 提 PR 更新 `[[versions]]`。

## 局限

- **私有框架。** serve-sim 依赖 Apple 未公开的 CoreSimulator、SimulatorKit 和 IOSurface。新版 Xcode 可能让推流或输入失效，
  直到 serve-sim 跟进；用 `npm install -g serve-sim` 更新。
- **Xcode 27。** 输入经过 Device Hub。如果轻点没反应，运行 `serve-sim repair-input -d <udid>`（会重启 SpringBoard 并关闭正在运行的 App），
  然后刷新工具窗口。不转发键盘输入。
- 整个 framebuffer 的 MJPEG 每帧几百 KB，本机回环没问题，不适合远程项目（helper 和模拟器必须在运行 OpenIDEA 的机器上）。
- 一次一台模拟器；单指（不支持双指缩放）。暂不支持键盘输入。
- serve-sim 只记得自己设置过的朝向：helper 启动时，插件会把设备转到 serve-sim 报告的朝向（竖屏），让画面和设备保持一致。
- 只支持 3200–3203 端口（frame 的 origin 写在清单里）。
- Mac 负载很高时 simctl 可能很慢（几秒到几分钟）。超过 60 秒的操作会报超时，但 simctl 之后仍可能生效。
- 推送需要一个 payload 文件；即使 payload 里写了 `"Simulator Target Bundle"`，也会发给你选的那个 App。

## 联系

问题、Bug 和建议：[GitHub Issues](https://github.com/wildcatDownstairs/openidea-ios-simulator/issues)。

## 许可证

[MIT](LICENSE)
