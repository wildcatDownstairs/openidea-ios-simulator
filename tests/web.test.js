// node --test tests/web.test.js   （放在 web/ 外：web/ 整个会打进插件包）
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const { nextSelection, deviceLabel, helperHint } = require('../web/logic.js');

const dev = (udid, state, name = 'iPhone 18 Pro Max', runtime = 'iOS 27.0') => ({ udid, name, state, runtime });

test('第一次拿到列表：取第一台', () => {
  assert.strictEqual(nextSelection(null, [dev('A', 'Shutdown'), dev('B', 'Shutdown')], null, false), 'A');
});

test('选中的没开、▶ 运行启动了同名的另一台：跟过去（这次的 bug）', () => {
  const before = [dev('EB87', 'Shutdown'), dev('63A7', 'Shutdown')];
  const after = [dev('63A7', 'Booted'), dev('EB87', 'Shutdown')];
  assert.strictEqual(nextSelection(before, after, 'EB87', false), '63A7');
  // 用户手动选过、但那台没开着：照样跟过去
  assert.strictEqual(nextSelection(before, after, 'EB87', true), '63A7');
});

test('手动选中的设备开着：别的设备启动也不切走', () => {
  const before = [dev('A', 'Booted'), dev('B', 'Shutdown')];
  const after = [dev('A', 'Booted'), dev('B', 'Booted')];
  assert.strictEqual(nextSelection(before, after, 'A', true), 'A');
  // 自动选中的（没手动选过）：跟新启动的
  assert.strictEqual(nextSelection(before, after, 'A', false), 'B');
});

test('没有新启动的设备：保持不动', () => {
  const list = [dev('A', 'Booted'), dev('B', 'Shutdown')];
  assert.strictEqual(nextSelection(list, list, 'B', true), 'B');
  // 选中的被关机：留在原处，不自动跳到其他早就开着的设备
  assert.strictEqual(nextSelection(list, [dev('A', 'Booted'), dev('B', 'Shutdown')], 'B', false), 'B');
  assert.strictEqual(nextSelection([dev('A', 'Booted')], [dev('A', 'Shutdown')], 'A', true), 'A');
});

test('选中的设备被删掉：取第一台', () => {
  assert.strictEqual(nextSelection([dev('A', 'Shutdown')], [dev('B', 'Shutdown')], 'A', true), 'B');
});

test('同名同版本的设备在标签里用 UDID 前 4 位区分', () => {
  const all = [dev('63A7406D', 'Booted'), dev('EB87CD4C', 'Shutdown'), dev('4B7B09D4', 'Shutdown', 'iPhone Air')];
  assert.strictEqual(deviceLabel(all[0], all), 'iPhone 18 Pro Max (63A7) — iOS 27.0 (Booted)');
  assert.strictEqual(deviceLabel(all[1], all), 'iPhone 18 Pro Max (EB87) — iOS 27.0');
  assert.strictEqual(deviceLabel(all[2], all), 'iPhone Air — iOS 27.0');
  // 同名不同系统版本：版本已经能区分，不加后缀
  const mixed = [dev('A1', 'Shutdown'), dev('B2', 'Shutdown', 'iPhone 18 Pro Max', 'iOS 26.0')];
  assert.strictEqual(deviceLabel(mixed[0], mixed), 'iPhone 18 Pro Max — iOS 27.0');
});

test('serve-sim 启动失败按报错分类', () => {
  const cases = [
    ['env: node: No such file or directory', "can't find Node"],
    ['Error: 无法启动 PTY：未授予 process:serve-sim 权限。', 'not allowed'],
    ['Error: Cannot start PTY: process:serve-sim capability not granted.', 'not allowed'],
    ['IpcError: process:serve-sim: no program was confirmed for serve-sim', 'not installed'],
    ["/x/serve-sim changed since it was approved for process:serve-sim; confirm the plugin's permissions again", 'changed'],
    ["/x/serve-sim: No such file or directory (os error 2); confirm the plugin's permissions again", 'not installed'],
    ['zsh: command not found: serve-sim', 'not installed'],
    ['exit 1 <boom>', 'stopped: exit 1 &lt;boom&gt;'],
  ];
  for (const [error, want] of cases) assert.ok(helperHint(error).includes(want), `${error} → ${helperHint(error)}`);
});
