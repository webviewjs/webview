import { expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

// Unlike the macOS GUI regressions, this only needs the built addon and Node.
const nativeTest = process.env.WEBVIEW_NATIVE_TESTS === '1' ? test : test.skip;
const fixture = fileURLToPath(new URL('./fixtures/libuv.mjs', import.meta.url));

for (const [scenario, output] of [
  ['callbacks', 'pumped'],
  ['unref', 'unreferenced'],
  ['set-unref', 'unreferenced'],
  ['process-exit', 'exited'],
]) {
  nativeTest(`Node libuv: ${scenario}`, () => {
    const child = spawnSync('node', [fixture, scenario], { encoding: 'utf8', timeout: 10000 });
    expect(child.error).toBeUndefined();
    expect(child.status, child.stderr).toBe(0);
    expect(child.stdout.trim()).toBe(output);
  });
}
