// The build VM's serial console as a shell: `node serial.mjs <socket> login` signs in as
// root (the FreeBSD VM image's root has no password) and turns echo off; `node serial.mjs
// <socket> run <seconds> <command>` runs one command, prints what it printed and exits with
// its status (124 when it took longer). Each command is fenced by marker lines carrying a
// fresh nonce, so its output is told from the console's echo and prompts. `node serial.mjs
// <monitor socket> type <text>` types on the VGA console through qemu's monitor (sendkey),
// for the first boot, before the serial login exists.
import { createConnection } from "node:net";
import { randomBytes } from "node:crypto";

/** The line sent for `command`: its markers around it, the end marker carrying `$?`. */
export function wrap(command, nonce) {
  return `echo __BEGIN_${nonce}__; (${command}); echo __END_${nonce}__ $?\n`;
}

/** The longest line sent to the console: the tty drops a line much past 300 characters. */
export const LINE = 256;

/**
 * `command` made fit the console: as it is when its wrapped line is short enough, else
 * `lines` (each acknowledged by an `__ACK_<nonce>_<n>__` line) append it base64-encoded to a
 * file in /tmp, and `command` decodes and runs that file.
 */
export function stage(command, nonce) {
  if (wrap(command, nonce).length <= LINE) return { lines: [], command };
  const file = `/tmp/s${nonce}`;
  const encoded = Buffer.from(command).toString("base64");
  const lines = [`: > ${file}; echo __ACK_${nonce}_0__\n`];
  const room = LINE - `printf %s  >> ${file}; echo __ACK_${nonce}_0000__\n`.length;
  for (let at = 0; at < encoded.length; at += room) {
    const part = encoded.slice(at, at + room);
    lines.push(`printf %s ${part} >> ${file}; echo __ACK_${nonce}_${lines.length}__\n`);
  }
  return {
    lines,
    command: `f=${file}; openssl base64 -d -A -in $f -out $f.sh && sh $f.sh; s=$?; rm -f $f $f.sh; exit $s`,
  };
}

/** The command's output and status from what the console showed so far, or null. */
export function extract(text, nonce) {
  const lines = text.replace(/\r/g, "").split("\n");
  const begin = lines.indexOf(`__BEGIN_${nonce}__`);
  if (begin < 0) return null;
  const endPattern = new RegExp(`^__END_${nonce}__ (\\d+)$`);
  for (let at = begin + 1; at < lines.length; at += 1) {
    const found = endPattern.exec(lines[at]);
    if (found) {
      const body = lines.slice(begin + 1, at);
      return {
        output: body.length ? `${body.join("\n")}\n` : "",
        status: Number(found[1]),
      };
    }
  }
  return null;
}

const NAMED = {
  " ": "spc",
  "\n": "ret",
  "-": "minus",
  "=": "equal",
  "/": "slash",
  ".": "dot",
  ",": "comma",
  ";": "semicolon",
  "'": "apostrophe",
  "\\": "backslash",
  "`": "grave_accent",
  "[": "bracket_left",
  "]": "bracket_right",
};
const SHIFTED = {
  '"': "apostrophe",
  _: "minus",
  "+": "equal",
  "?": "slash",
  ">": "dot",
  "<": "comma",
  ":": "semicolon",
  "|": "backslash",
  "~": "grave_accent",
  "{": "bracket_left",
  "}": "bracket_right",
  "!": "1",
  "@": "2",
  "#": "3",
  $: "4",
  "%": "5",
  "^": "6",
  "&": "7",
  "*": "8",
  "(": "9",
  ")": "0",
};

/** `text` as qemu `sendkey` names on a US layout. */
export function keys(text) {
  return [...text].map((char) => {
    if (/^[a-z0-9]$/.test(char)) return char;
    if (/^[A-Z]$/.test(char)) return `shift-${char.toLowerCase()}`;
    if (char in NAMED) return NAMED[char];
    if (char in SHIFTED) return `shift-${SHIFTED[char]}`;
    throw new Error(`no key for ${JSON.stringify(char)}`);
  });
}

async function type(monitor, text) {
  const connection = await session(monitor, () => {});
  for (const key of keys(text)) {
    connection.write(`sendkey ${key}\n`);
    await new Promise((done) => setTimeout(done, 40));
  }
  connection.end();
  return 0;
}

function session(socket, onData) {
  return new Promise((resolve, reject) => {
    const connection = createConnection(socket);
    connection.setEncoding("utf8");
    connection.on("data", onData);
    connection.once("connect", () => resolve(connection));
    connection.once("error", reject);
  });
}

/** Signs root in on the console (or finds a shell there already); 0 once signed in. */
export async function login(socket, limit = 300_000) {
  let seen = "";
  const connection = await session(socket, (data) => {
    seen += data;
  });
  const deadline = Date.now() + limit;
  // Enter (CR) shows the prompt: login's, or a shell's if signed in already. Not LF: the
  // loader stops its autoboot for any key but Enter. An Enter sent while getty respawns is
  // lost, so it's sent again every 5 s until a prompt shows.
  let nudged = 0;
  while (Date.now() < deadline) {
    if (Date.now() - nudged >= 5000) {
      connection.write("\r");
      nudged = Date.now();
    }
    await new Promise((done) => setTimeout(done, 1000));
    if (/login: *$/.test(seen)) {
      seen = "";
      connection.write("root\n");
    } else if (/[#$] *$/.test(seen)) {
      connection.write("stty -echo; export PAGER=cat\n");
      connection.end();
      return 0;
    }
  }
  connection.end();
  console.error(`serial: no login prompt or shell within ${limit / 1000} s`);
  return 1;
}

async function run(socket, seconds, command) {
  const nonce = randomBytes(6).toString("hex");
  let seen = "";
  let result = null;
  const connection = await session(socket, (data) => {
    seen += data;
    result = extract(seen, nonce);
  });
  const deadline = Date.now() + seconds * 1000;
  const staged = stage(command, nonce);
  for (const [at, line] of staged.lines.entries()) {
    connection.write(line);
    const ack = new RegExp(`^__ACK_${nonce}_${at}__\r?$`, "m");
    while (!ack.test(seen) && Date.now() < deadline) {
      await new Promise((done) => setTimeout(done, 50));
    }
  }
  connection.write(wrap(staged.command, nonce));
  while (result === null && Date.now() < deadline) {
    await new Promise((done) => setTimeout(done, 200));
  }
  connection.end();
  if (result === null) {
    console.error(`serial: no end of the command within ${seconds} s`);
    return 124;
  }
  process.stdout.write(result.output);
  return result.status;
}

const [socket, verb, ...rest] = process.argv.slice(2);
if (import.meta.url === `file://${process.argv[1]}`) {
  if (verb === "login") process.exit(await login(socket));
  if (verb === "type" && rest.length === 1)
    process.exit(await type(socket, rest[0]));
  if (verb === "run" && rest.length >= 2)
    process.exit(await run(socket, Number(rest[0]), rest.slice(1).join(" ")));
  console.error(
    "usage: node serial.mjs <socket> login | run <seconds> <command> | type <text>",
  );
  process.exit(2);
}
