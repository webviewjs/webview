/**
 * Whether the host runtime is Node.js, whose libuv loop accepts handles from addons. Bun and
 * Deno load N-API addons without such a loop, and Bun's exported libuv functions abort the
 * process when called.
 * @param versions The runtime's `process.versions`.
 */
export function hostsLibuvLoop(versions: NodeJS.ProcessVersions): boolean {
  return versions.bun === undefined && versions.deno === undefined;
}
