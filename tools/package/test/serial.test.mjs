import { test } from "node:test";
import assert from "node:assert/strict";
import { wrap, extract, keys } from "../serial.mjs";

test("a command is wrapped between its own markers", () => {
  assert.equal(
    wrap("uname -r", "n1"),
    "echo __BEGIN_n1__; uname -r; echo __END_n1__ $?\n",
  );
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
