// record.mjs <version> < sums: the manifest JSON from `version <v>` then `sha256 -r` lines
// ("<hex> <path>"), refusing a box that runs another version.
import { readFileSync } from "node:fs";

const version = process.argv[2];
const lines = readFileSync(0, "utf8").split("\n").filter(Boolean);
const running = lines.find((line) => line.startsWith("version "))?.slice(8);
if (running !== version) {
  console.error(
    `the box runs ${running ?? "an unknown version"}, not ${version}`,
  );
  process.exit(1);
}
const files = {};
for (const line of lines) {
  if (line.startsWith("version ")) continue;
  const match = /^([0-9a-f]{64}) (.+)$/.exec(line);
  if (!match) {
    console.error(`not a checksum line: ${line}`);
    process.exit(1);
  }
  files[match[2]] = match[1];
}
const sorted = Object.fromEntries(
  Object.keys(files)
    .sort()
    .map((path) => [path, files[path]]),
);
process.stdout.write(
  `${JSON.stringify({ version, files: sorted }, null, 1)}\n`,
);
