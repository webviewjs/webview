import { createRequire } from 'node:module';
import { expect, test } from 'bun:test';

const require = createRequire(import.meta.url);
const { hostsLibuvLoop } = require('../../dist/internal/application/host-runtime.js');

test('Node.js hosts a libuv loop for the native event pump', () => {
  expect(hostsLibuvLoop({ node: '24.0.0', uv: '1.51.0' })).toBe(true);
});

test('Bun and Deno use the polling fallback', () => {
  expect(hostsLibuvLoop({ node: '24.3.0', bun: '1.4.2' })).toBe(false);
  expect(hostsLibuvLoop({ node: '22.0.0', deno: '2.5.0' })).toBe(false);
});

test('the current Bun test runtime uses the polling fallback', () => {
  expect(hostsLibuvLoop(process.versions)).toBe(false);
});
