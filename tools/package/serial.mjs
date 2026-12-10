// The build VM's serial console as a shell: `node serial.mjs <socket> login` signs in as
// root (the FreeBSD VM image's root has no password) and turns echo off; `node serial.mjs
// <socket> run <seconds> <command>` runs one command, prints what it printed and exits with
// its status (124 when it took longer, 125 when the console lost part of a staged command,
// which then never runs). Each command is fenced by marker lines carrying a fresh nonce, so
// its output is told from the console's echo and prompts. `node serial.mjs
// <monitor socket> type <text>` types on the VGA console through qemu's monitor (sendkey),
// for the first boot, before the serial login exists.
import { createConnection } from "node:net";
import { createHash, randomBytes } from "node:crypto";

/**
 * The line sent for `command`: its markers around it, the end marker carrying `$?`. The end
 * marker starts with a newline of its own, so it's on its own line even after output with no
 * final newline.
 */
export function wrap(command, nonce) {
  return `echo __BEGIN_${nonce}__; (${command}); printf '\\n__END_%s__ %s\\n' ${nonce} $?\n`;
}

/** The longest line sent to the console: the tty drops a line much past 300 characters. */
export const LINE = 256;

/**
 * `command` made fit the console: as it is when its wrapped line is short enough, else
 * `lines` (each acknowledged by an `__ACK_<nonce>_<n>__` line) append it base64-encoded to
 * `file` in /tmp, and `command` runs it. The last line decodes it and acknowledges only when
 * its SHA-256 is the command's, else answers `__NACK_<nonce>__`.
 */
export function stage(command, nonce) {
  if (wrap(command, nonce).length <= LINE) return { lines: [], command };
  const file = `/tmp/s${nonce}`;
  const encoded = Buffer.from(command).toString("base64");
  const lines = [`: > ${file}; echo __ACK_${nonce}_0__\n`];
  const room =
    LINE - `printf %s  >> ${file}; echo __ACK_${nonce}_0000__\n`.length;
  for (let at = 0; at < encoded.length; at += room) {
    const part = encoded.slice(at, at + room);
    lines.push(
      `printf %s ${part} >> ${file}; echo __ACK_${nonce}_${lines.length}__\n`,
    );
  }
  const hash = createHash("sha256").update(command).digest("hex");
  lines.push(
    `f=${file}; openssl base64 -d -A -in $f -out $f.sh && openssl sha256 -r $f.sh | grep -q ^${hash} && echo __ACK_${nonce}_${lines.length}__ || echo __NACK_${nonce}__\n`,
  );
  return {
    lines,
    command: `f=${file}; sh $f.sh; s=$?; rm -f $f $f.sh; exit $s`,
    file,
  };
}

/**
 * The command's output and status from what the console showed so far, or null: what lies
 * between the begin marker's line and the newline the end marker starts with.
 */
export function extract(text, nonce) {
  const shown = text.replace(/\r/g, "");
  const begin = new RegExp(`(?:^|\\n)__BEGIN_${nonce}__\\n`).exec(shown);
  if (!begin) return null;
  const rest = shown.slice(begin.index + begin[0].length);
  const end = new RegExp(`\\n__END_${nonce}__ (\\d+)\\n`).exec(rest);
  if (!end) return null;
  return { output: rest.slice(0, end.index), status: Number(end[1]) };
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

export async function run(socket, seconds, command) {
  const nonce = randomBytes(6).toString("hex");
  let seen = "";
  let result = null;
  const connection = await session(socket, (data) => {
    seen += data;
    result = extract(seen, nonce);
  });
  const deadline = Date.now() + seconds * 1000;
  const staged = stage(command, nonce);
  const nack = new RegExp(`^__NACK_${nonce}__\r?$`, "m");
  for (const [at, line] of staged.lines.entries()) {
    connection.write(line);
    const ack = new RegExp(`^__ACK_${nonce}_${at}__\r?$`, "m");
    while (!ack.test(seen) && !nack.test(seen) && Date.now() < deadline) {
      await new Promise((done) => setTimeout(done, 50));
    }
    if (!ack.test(seen)) {
      // A lost or changed line: the staged file is incomplete, so it never runs.
      connection.write(`rm -f ${staged.file} ${staged.file}.sh\n`);
      connection.end();
      console.error(
        `serial: the console lost part of the staged command (line ${at})`,
      );
      return 125;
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
