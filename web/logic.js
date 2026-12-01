'use strict';
// 页面里不碰 DOM 的规则：index.html 用 <script src> 引入，tests/web.test.js 用 node 测试。

// ---- 选中哪台模拟器 ----
// prev：上一次的设备列表（第一次为 null）；next：这一次的；selected：当前选中的 udid；
// pinned：用户在下拉框里手动选过、且之后没被自动切走。
// 规则：
// - 手动选中的设备正开着时，不切走；
// - 否则两次刷新之间有设备新启动（比如 ▶ 运行启动了另一台），就跟过去；
// - 选中的设备还在列表里就不动，不在了取第一台（列表里已启动的排在前面）。
function nextSelection(prev, next, selected, pinned) {
  const cur = next.find((d) => d.udid === selected);
  if (cur?.state === 'Booted' && pinned) return selected;
  if (prev) {
    const wasBooted = new Set(prev.filter((d) => d.state === 'Booted').map((d) => d.udid));
    const fresh = next.find((d) => d.state === 'Booted' && !wasBooted.has(d.udid));
    if (fresh && fresh.udid !== selected) return fresh.udid;
  }
  if (cur) return selected;
  return next[0]?.udid ?? null;
}

// 同名、同系统版本的设备（比如两台 iPhone 18 Pro Max · iOS 27.0）后面加 UDID 前 4 位区分
function deviceSuffix(d, all) {
  const twins = all.filter((x) => x.name === d.name && x.runtime === d.runtime);
  return twins.length > 1 ? d.udid.slice(0, 4) : '';
}
function deviceLabel(d, all) {
  const suffix = deviceSuffix(d, all);
  return `${d.name}${suffix ? ` (${suffix})` : ''} — ${d.runtime}${d.state === 'Booted' ? ' (Booted)' : ''}`;
}

// ---- serve-sim 启动失败时的提示 ----
const escapeHtml = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
// 能分出三种：允许时 PATH 里没有 serve-sim（没装）、装过后被更新或删掉（这两条是后端英文报错），
// 以及没允许（前端按界面语言翻译，只能认出里面的 process:serve-sim），所以它放在最后判断
const RETRY = '<br><button class="text" id="retry">Retry</button>';
const ALREADY = '<small>Your app may already be running in Simulator.app; this panel only mirrors the simulator screen.</small>';
const INSTALL = '<code>npm install -g serve-sim</code>';
const WHERE = 'Settings › Plugins › iOS Simulator';
// 「Reset executable」让宿主重新在 PATH 里找 serve-sim；IDE 的 PATH 不含 nvm 等目录时，用「Choose executable…」手动选
const REPIN = `then in ${WHERE}, under <code>process:serve-sim</code>, click <i>Reset executable</i> `
  + '(or <i>Choose executable…</i> and pick the file <code>which serve-sim</code> prints).';
function helperHint(error) {
  // serve-sim 是 `#!/usr/bin/env node` 脚本：IDE 的 PATH（取自登录 shell）里没有 node 时，一启动就退出
  if (/env: node|node: (command )?not found/i.test(error)) {
    return '<b>serve-sim can\'t find Node.</b><br>serve-sim is installed, but <code>node</code> is not on the PATH OpenIDEA '
      + 'takes from your login shell. Set up Node in your shell profile (for nvm or Homebrew, in <code>~/.zprofile</code> or '
      + `<code>~/.zshrc</code>) so a new terminal finds <code>node</code>, then restart OpenIDEA.${RETRY}${ALREADY}`;
  }
  if (/no program was confirmed|no such (file|program)|not found|ENOENT/i.test(error)) {
    return '<b>serve-sim is not installed.</b><br>This panel streams the simulator through serve-sim (Node 20+, Apple silicon). '
      + `Install it:<br>${INSTALL}<br>${REPIN}${RETRY}${ALREADY}`;
  }
  if (/changed|is missing|confirm the plugin's permissions again/i.test(error)) {
    return '<b>serve-sim changed since it was allowed</b> (updated, moved or removed).<br>'
      + `Reinstall it if needed (${INSTALL}), ${REPIN}${RETRY}${ALREADY}`;
  }
  if (/process:serve-sim|was not granted/i.test(error)) {
    return `<b>serve-sim is not allowed.</b><br>Tick <code>process:serve-sim</code> in ${WHERE}. `
      + `If serve-sim is not installed yet, install it first:<br>${INSTALL}${RETRY}${ALREADY}`;
  }
  return `serve-sim stopped: ${escapeHtml(error)}${RETRY}`;
}

if (typeof module !== 'undefined') module.exports = { nextSelection, deviceSuffix, deviceLabel, helperHint };
