import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { wrap, extract, keys, stage, LINE } from "../serial.mjs";

test("a command is wrapped between its own markers", () => {
  assert.equal(
    wrap("uname -r", "n1"),
    "echo __BEGIN_n1__; (uname -r); echo __END_n1__ $?\n",
  );
});

test("a command that exits still ends with its marker, so the console's shell survives it", () => {
  const shown = execFileSync("sh", ["-c", wrap("echo hi; exit 3", "n4")], {
    encoding: "utf8",
  });
  assert.deepEqual(extract(shown, "n4"), { output: "hi\n", status: 3 });
});

test("the output is what lies between the marker lines, with the exit status", () => {
  const console =
    "root@build:~ # echo __BEGIN_n1__; uname -r; echo __END_n1__ $?\r\n" +
    "__BEGIN_n1__\r\n15.1-RELEASE-p7\r\n__END_n1__ 0\r\nroot@build:~ # ";
  assert.deepEqual(extract(console, "n1"), {
    output: "15.1-RELEASE-p7\n",
    status: 0,
  });
});

test("an unfinished command has no result yet", () => {
  assert.equal(extract("__BEGIN_n2__\r\npartial\r\n", "n2"), null);
});

test("a failing command keeps its status, and the echoed command line isn't a marker", () => {
  const console =
    "# echo __BEGIN_n3__; false; echo __END_n3__ $?\r\n__BEGIN_n3__\r\n__END_n3__ 1\r\n";
  assert.deepEqual(extract(console, "n3"), { output: "", status: 1 });
});

test("text becomes qemu sendkey names, shifted where the US layout needs it", () => {
  assert.deepEqual(keys('a B1 "/_\n'), [
    "a",
    "spc",
    "shift-b",
    "1",
    "spc",
    "shift-apostrophe",
    "slash",
    "shift-minus",
    "ret",
  ]);
});

test("a character with no key is refused", () => {
  assert.throws(() => keys("é"), /no key for/);
});

test("login nudges the console with Enter until a prompt shows, never a bare newline (the loader stops its autoboot for any key but Enter)", async () => {
  const { createServer } = await import("node:net");
  const { mkdtempSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const { join } = await import("node:path");
  const { login } = await import("../serial.mjs");
  const socket = join(mkdtempSync(join(tmpdir(), "serial-")), "console.sock");
  let newlines = 0;
  let stray = false;
  let signIn;
  const signedIn = new Promise((done) => {
    signIn = done;
  });
  const server = createServer((connection) => {
    connection.setEncoding("utf8");
    connection.on("data", (data) => {
      if (data === "\n") stray = true;
      else if (data === "\r") {
        newlines += 1;
        // getty respawning: the first Enter is lost.
        if (newlines > 1) connection.write("\r\nlogin: ");
      } else if (data === "root\n") connection.write("\r\nroot@build:~ # ");
      else if (data.startsWith("stty -echo")) signIn(true);
    });
  });
  await new Promise((done) => server.listen(socket, done));
  try {
    assert.equal(await login(socket, 30_000), 0);
    assert.equal(await signedIn, true);
    assert.equal(stray, false, "a bare newline reached the console");
  } finally {
    server.close();
  }
});

test("a short command goes to the console as it is", () => {
  assert.deepEqual(stage("uname -r", "n5"), { lines: [], command: "uname -r" });
});

test("a long command reaches the console in short lines (the tty drops a longer one) and runs as written", () => {
  const long = `echo ${"x".repeat(600)} 'it''s' | wc -c; exit 3`;
  const { lines, command } = stage(long, "n6");
  for (const line of [...lines, wrap(command, "n6")]) assert.ok(line.length <= LINE, line);
  const shown = execFileSync("sh", ["-c", `${lines.join("")}${wrap(command, "n6")}`], {
    encoding: "utf8",
  });
  assert.deepEqual(extract(shown, "n6"), { output: "605\n", status: 3 });
  for (let at = 0; at < lines.length; at += 1) assert.match(shown, new RegExp(`^__ACK_n6_${at}__$`, "m"));
});
