import { expect, test } from 'bun:test';
import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const packageRoot = join(dirname(fileURLToPath(import.meta.url)), '..');

test('builds one executable entry for both npm bin aliases', async () => {
  const manifest = JSON.parse(await readFile(join(packageRoot, 'package.json'), 'utf8'));
  expect(manifest.bin).toEqual({
    'create-webview': './dist/index.js',
    'create-webview-app': './dist/index.js',
  });

  const entry = await readFile(join(packageRoot, 'dist/index.js'), 'utf8');
  expect(entry.startsWith('#!/usr/bin/env node\n')).toBeTruthy();
});

test('publishes only built files, README, and MIT license', async () => {
  const manifest = JSON.parse(await readFile(join(packageRoot, 'package.json'), 'utf8'));
  expect(manifest.files).toEqual(['dist/', 'README.md', 'LICENSE']);
  expect(manifest.type).toBe('module');
  expect(manifest.engines.node).toBe('>=22');
  expect(manifest.license).toBe('MIT');
  expect(await readFile(join(packageRoot, 'README.md'), 'utf8')).toBeTruthy();
  expect(await readFile(join(packageRoot, 'LICENSE'), 'utf8')).toMatch(/^MIT License/m);
  expect(manifest.dependencies.giget).toMatch(/^\^\d/);
});

test('keeps downloadable basic starters in the repository root with workspace dependencies', async () => {
  const examplesRoot = join(packageRoot, '../..', 'examples');
  const rootManifest = JSON.parse(await readFile(join(packageRoot, '../..', 'package.json'), 'utf8'));
  expect(rootManifest.workspaces).toContain('examples/*');
  for (const example of ['basic-ts', 'basic-js']) {
    const exampleManifest = JSON.parse(await readFile(join(examplesRoot, example, 'package.json'), 'utf8'));
    expect(exampleManifest.private).toBe(true);
    expect(exampleManifest.engines.node).toBe('>=22');
    expect(exampleManifest.dependencies['@webviewjs/webview']).toBe('workspace:*');
    expect(await readFile(join(examplesRoot, example, 'README.md'), 'utf8')).toBeTruthy();
  }
});
