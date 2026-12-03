// The QR encoder the stock Users and WireGuard pages draw their codes with: 26.7.10's
// `qrcode.js` with `qrcode_UTF8.js`, ported to TypeScript (byte mode over the text's UTF-8
// bytes, the error correction level M `jquery.qrcode` asks for, the version chosen by
// length, and the mask with the fewest lost points), so the code is the same.
//
// QRCode for JavaScript
// Copyright (c) 2009 Kazuhiko Arase
// URL: http://www.d-project.com/
// Licensed under the MIT license: http://www.opensource.org/licenses/mit-license.php
// The word "QR Code" is registered trademark of DENSO WAVE INCORPORATED
//   http://www.denso-wave.com/qrcode/faqpatent-e.html

/** `QRErrorCorrectLevel`. */
export const Level = { L: 1, M: 0, Q: 3, H: 2 } as const;

const MODE_8BIT_BYTE = 1 << 2;
const PAD0 = 0xec;
const PAD1 = 0x11;

const PATTERN_POSITION_TABLE: number[][] = [
  [],
  [6, 18],
  [6, 22],
  [6, 26],
  [6, 30],
  [6, 34],
  [6, 22, 38],
  [6, 24, 42],
  [6, 26, 46],
  [6, 28, 50],
  [6, 30, 54],
  [6, 32, 58],
  [6, 34, 62],
  [6, 26, 46, 66],
  [6, 26, 48, 70],
  [6, 26, 50, 74],
  [6, 30, 54, 78],
  [6, 30, 56, 82],
  [6, 30, 58, 86],
  [6, 34, 62, 90],
  [6, 28, 50, 72, 94],
  [6, 26, 50, 74, 98],
  [6, 30, 54, 78, 102],
  [6, 28, 54, 80, 106],
  [6, 32, 58, 84, 110],
  [6, 30, 58, 86, 114],
  [6, 34, 62, 90, 118],
  [6, 26, 50, 74, 98, 122],
  [6, 30, 54, 78, 102, 126],
  [6, 26, 52, 78, 104, 130],
  [6, 30, 56, 82, 108, 134],
  [6, 34, 60, 86, 112, 138],
  [6, 30, 58, 86, 114, 142],
  [6, 34, 62, 90, 118, 146],
  [6, 30, 54, 78, 102, 126, 150],
  [6, 24, 50, 76, 102, 128, 154],
  [6, 28, 54, 80, 106, 132, 158],
  [6, 32, 58, 84, 110, 136, 162],
  [6, 26, 54, 82, 110, 138, 166],
  [6, 30, 58, 86, 114, 142, 170],
];

/** `QRRSBlock.RS_BLOCK_TABLE`: per version, L, M, Q, H, as (count, total, data) runs. */
const RS_BLOCK_TABLE: number[][] = [
  [1, 26, 19],
  [1, 26, 16],
  [1, 26, 13],
  [1, 26, 9],
  [1, 44, 34],
  [1, 44, 28],
  [1, 44, 22],
  [1, 44, 16],
  [1, 70, 55],
  [1, 70, 44],
  [2, 35, 17],
  [2, 35, 13],
  [1, 100, 80],
  [2, 50, 32],
  [2, 50, 24],
  [4, 25, 9],
  [1, 134, 108],
  [2, 67, 43],
  [2, 33, 15, 2, 34, 16],
  [2, 33, 11, 2, 34, 12],
  [2, 86, 68],
  [4, 43, 27],
  [4, 43, 19],
  [4, 43, 15],
  [2, 98, 78],
  [4, 49, 31],
  [2, 32, 14, 4, 33, 15],
  [4, 39, 13, 1, 40, 14],
  [2, 121, 97],
  [2, 60, 38, 2, 61, 39],
  [4, 40, 18, 2, 41, 19],
  [4, 40, 14, 2, 41, 15],
  [2, 146, 116],
  [3, 58, 36, 2, 59, 37],
  [4, 36, 16, 4, 37, 17],
  [4, 36, 12, 4, 37, 13],
  [2, 86, 68, 2, 87, 69],
  [4, 69, 43, 1, 70, 44],
  [6, 43, 19, 2, 44, 20],
  [6, 43, 15, 2, 44, 16],
  [4, 101, 81],
  [1, 80, 50, 4, 81, 51],
  [4, 50, 22, 4, 51, 23],
  [3, 36, 12, 8, 37, 13],
  [2, 116, 92, 2, 117, 93],
  [6, 58, 36, 2, 59, 37],
  [4, 46, 20, 6, 47, 21],
  [7, 42, 14, 4, 43, 15],
  [4, 133, 107],
  [8, 59, 37, 1, 60, 38],
  [8, 44, 20, 4, 45, 21],
  [12, 33, 11, 4, 34, 12],
  [3, 145, 115, 1, 146, 116],
  [4, 64, 40, 5, 65, 41],
  [11, 36, 16, 5, 37, 17],
  [11, 36, 12, 5, 37, 13],
  [5, 109, 87, 1, 110, 88],
  [5, 65, 41, 5, 66, 42],
  [5, 54, 24, 7, 55, 25],
  [11, 36, 12],
  [5, 122, 98, 1, 123, 99],
  [7, 73, 45, 3, 74, 46],
  [15, 43, 19, 2, 44, 20],
  [3, 45, 15, 13, 46, 16],
  [1, 135, 107, 5, 136, 108],
  [10, 74, 46, 1, 75, 47],
  [1, 50, 22, 15, 51, 23],
  [2, 42, 14, 17, 43, 15],
  [5, 150, 120, 1, 151, 121],
  [9, 69, 43, 4, 70, 44],
  [17, 50, 22, 1, 51, 23],
  [2, 42, 14, 19, 43, 15],
  [3, 141, 113, 4, 142, 114],
  [3, 70, 44, 11, 71, 45],
  [17, 47, 21, 4, 48, 22],
  [9, 39, 13, 16, 40, 14],
  [3, 135, 107, 5, 136, 108],
  [3, 67, 41, 13, 68, 42],
  [15, 54, 24, 5, 55, 25],
  [15, 43, 15, 10, 44, 16],
  [4, 144, 116, 4, 145, 117],
  [17, 68, 42],
  [17, 50, 22, 6, 51, 23],
  [19, 46, 16, 6, 47, 17],
  [2, 139, 111, 7, 140, 112],
  [17, 74, 46],
  [7, 54, 24, 16, 55, 25],
  [34, 37, 13],
  [4, 151, 121, 5, 152, 122],
  [4, 75, 47, 14, 76, 48],
  [11, 54, 24, 14, 55, 25],
  [16, 45, 15, 14, 46, 16],
  [6, 147, 117, 4, 148, 118],
  [6, 73, 45, 14, 74, 46],
  [11, 54, 24, 16, 55, 25],
  [30, 46, 16, 2, 47, 17],
  [8, 132, 106, 4, 133, 107],
  [8, 75, 47, 13, 76, 48],
  [7, 54, 24, 22, 55, 25],
  [22, 45, 15, 13, 46, 16],
  [10, 142, 114, 2, 143, 115],
  [19, 74, 46, 4, 75, 47],
  [28, 50, 22, 6, 51, 23],
  [33, 46, 16, 4, 47, 17],
  [8, 152, 122, 4, 153, 123],
  [22, 73, 45, 3, 74, 46],
  [8, 53, 23, 26, 54, 24],
  [12, 45, 15, 28, 46, 16],
  [3, 147, 117, 10, 148, 118],
  [3, 73, 45, 23, 74, 46],
  [4, 54, 24, 31, 55, 25],
  [11, 45, 15, 31, 46, 16],
  [7, 146, 116, 7, 147, 117],
  [21, 73, 45, 7, 74, 46],
  [1, 53, 23, 37, 54, 24],
  [19, 45, 15, 26, 46, 16],
  [5, 145, 115, 10, 146, 116],
  [19, 75, 47, 10, 76, 48],
  [15, 54, 24, 25, 55, 25],
  [23, 45, 15, 25, 46, 16],
  [13, 145, 115, 3, 146, 116],
  [2, 74, 46, 29, 75, 47],
  [42, 54, 24, 1, 55, 25],
  [23, 45, 15, 28, 46, 16],
  [17, 145, 115],
  [10, 74, 46, 23, 75, 47],
  [10, 54, 24, 35, 55, 25],
  [19, 45, 15, 35, 46, 16],
  [17, 145, 115, 1, 146, 116],
  [14, 74, 46, 21, 75, 47],
  [29, 54, 24, 19, 55, 25],
  [11, 45, 15, 46, 46, 16],
  [13, 145, 115, 6, 146, 116],
  [14, 74, 46, 23, 75, 47],
  [44, 54, 24, 7, 55, 25],
  [59, 46, 16, 1, 47, 17],
  [12, 151, 121, 7, 152, 122],
  [12, 75, 47, 26, 76, 48],
  [39, 54, 24, 14, 55, 25],
  [22, 45, 15, 41, 46, 16],
  [6, 151, 121, 14, 152, 122],
  [6, 75, 47, 34, 76, 48],
  [46, 54, 24, 10, 55, 25],
  [2, 45, 15, 64, 46, 16],
  [17, 152, 122, 4, 153, 123],
  [29, 74, 46, 14, 75, 47],
  [49, 54, 24, 10, 55, 25],
  [24, 45, 15, 46, 46, 16],
  [4, 152, 122, 18, 153, 123],
  [13, 74, 46, 32, 75, 47],
  [48, 54, 24, 14, 55, 25],
  [42, 45, 15, 32, 46, 16],
  [20, 147, 117, 4, 148, 118],
  [40, 75, 47, 7, 76, 48],
  [43, 54, 24, 22, 55, 25],
  [10, 45, 15, 67, 46, 16],
  [19, 148, 118, 6, 149, 119],
  [18, 75, 47, 31, 76, 48],
  [34, 54, 24, 34, 55, 25],
  [20, 45, 15, 61, 46, 16],
];

function at(list: number[], index: number): number {
  return list[index] ?? 0;
}

const EXP_TABLE: number[] = new Array<number>(256).fill(0);
const LOG_TABLE: number[] = new Array<number>(256).fill(0);
for (let i = 0; i < 8; i++) EXP_TABLE[i] = 1 << i;
for (let i = 8; i < 256; i++)
  EXP_TABLE[i] =
    at(EXP_TABLE, i - 4) ^
    at(EXP_TABLE, i - 5) ^
    at(EXP_TABLE, i - 6) ^
    at(EXP_TABLE, i - 8);
for (let i = 0; i < 255; i++) LOG_TABLE[at(EXP_TABLE, i)] = i;

function glog(n: number): number {
  if (n < 1) throw new Error(`glog(${n})`);
  return at(LOG_TABLE, n);
}

function gexp(n: number): number {
  let value = n;
  while (value < 0) value += 255;
  while (value >= 256) value -= 255;
  return at(EXP_TABLE, value);
}

/** `QRPolynomial`: leading zeros dropped, `shift` zeros appended. */
class Polynomial {
  readonly num: number[];
  constructor(num: number[], shift: number) {
    let offset = 0;
    while (offset < num.length && num[offset] === 0) offset++;
    this.num = new Array<number>(num.length - offset + shift).fill(0);
    for (let i = 0; i < num.length - offset; i++)
      this.num[i] = at(num, i + offset);
  }
  get length(): number {
    return this.num.length;
  }
  get(index: number): number {
    return at(this.num, index);
  }
  multiply(e: Polynomial): Polynomial {
    const num = new Array<number>(this.length + e.length - 1).fill(0);
    for (let i = 0; i < this.length; i++)
      for (let j = 0; j < e.length; j++)
        num[i + j] = at(num, i + j) ^ gexp(glog(this.get(i)) + glog(e.get(j)));
    return new Polynomial(num, 0);
  }
  mod(e: Polynomial): Polynomial {
    if (this.length - e.length < 0) return this;
    const ratio = glog(this.get(0)) - glog(e.get(0));
    const num = [...this.num];
    for (let i = 0; i < e.length; i++)
      num[i] = at(num, i) ^ gexp(glog(e.get(i)) + ratio);
    return new Polynomial(num, 0).mod(e);
  }
}

class BitBuffer {
  readonly buffer: number[] = [];
  length = 0;
  put(num: number, length: number) {
    for (let i = 0; i < length; i++)
      this.putBit(((num >>> (length - i - 1)) & 1) === 1);
  }
  putBit(bit: boolean) {
    const index = Math.floor(this.length / 8);
    if (this.buffer.length <= index) this.buffer.push(0);
    if (bit)
      this.buffer[index] =
        at(this.buffer, index) | (0x80 >>> (this.length % 8));
    this.length++;
  }
}

interface Block {
  totalCount: number;
  dataCount: number;
}

const LEVELS: number[] = [Level.L, Level.M, Level.Q, Level.H];

function rsBlocks(typeNumber: number, level: number): Block[] {
  const table = RS_BLOCK_TABLE[(typeNumber - 1) * 4 + LEVELS.indexOf(level)];
  if (!table)
    throw new Error(
      `bad rs block @ typeNumber:${typeNumber}/errorCorrectLevel:${level}`,
    );
  const blocks: Block[] = [];
  for (let i = 0; i < table.length / 3; i++) {
    for (let j = 0; j < at(table, i * 3); j++)
      blocks.push({
        totalCount: at(table, i * 3 + 1),
        dataCount: at(table, i * 3 + 2),
      });
  }
  return blocks;
}

function lengthInBits(type: number): number {
  if (type >= 1 && type < 10) return 8;
  if (type < 41) return 16;
  throw new Error(`type:${type}`);
}

/** The text in byte mode, as its UTF-8 bytes (`qrcode_UTF8.js`'s stringToBytes). */
function writeData(buffer: BitBuffer, text: string, typeNumber: number) {
  const bytes = new TextEncoder().encode(text);
  buffer.put(MODE_8BIT_BYTE, 4);
  buffer.put(bytes.length, lengthInBits(typeNumber));
  for (const byte of bytes) buffer.put(byte, 8);
}

function errorCorrectPolynomial(length: number): Polynomial {
  let a = new Polynomial([1], 0);
  for (let i = 0; i < length; i++)
    a = a.multiply(new Polynomial([1, gexp(i)], 0));
  return a;
}

function createData(typeNumber: number, level: number, text: string): number[] {
  const blocks = rsBlocks(typeNumber, level);
  const buffer = new BitBuffer();
  writeData(buffer, text, typeNumber);
  const total = blocks.reduce((sum, block) => sum + block.dataCount, 0) * 8;
  if (buffer.length > total)
    throw new Error(`code length overflow. (${buffer.length}>${total})`);
  if (buffer.length + 4 <= total) buffer.put(0, 4);
  while (buffer.length % 8 !== 0) buffer.putBit(false);
  for (;;) {
    if (buffer.length >= total) break;
    buffer.put(PAD0, 8);
    if (buffer.length >= total) break;
    buffer.put(PAD1, 8);
  }
  let offset = 0;
  let maxDc = 0;
  let maxEc = 0;
  const dc: number[][] = [];
  const ec: number[][] = [];
  for (const block of blocks) {
    const ecCount = block.totalCount - block.dataCount;
    maxDc = Math.max(maxDc, block.dataCount);
    maxEc = Math.max(maxEc, ecCount);
    const data = Array.from(
      { length: block.dataCount },
      (_, i) => 0xff & at(buffer.buffer, i + offset),
    );
    offset += block.dataCount;
    const rsPoly = errorCorrectPolynomial(ecCount);
    const modPoly = new Polynomial(data, rsPoly.length - 1).mod(rsPoly);
    const codes = Array.from({ length: rsPoly.length - 1 }, (_, i) => {
      const index = i + modPoly.length - (rsPoly.length - 1);
      return index >= 0 ? modPoly.get(index) : 0;
    });
    dc.push(data);
    ec.push(codes);
  }
  const out: number[] = [];
  for (let i = 0; i < maxDc; i++)
    for (const data of dc) if (i < data.length) out.push(at(data, i));
  for (let i = 0; i < maxEc; i++)
    for (const codes of ec) if (i < codes.length) out.push(at(codes, i));
  return out;
}

const G15 =
  (1 << 10) | (1 << 8) | (1 << 5) | (1 << 4) | (1 << 2) | (1 << 1) | (1 << 0);
const G18 =
  (1 << 12) |
  (1 << 11) |
  (1 << 10) |
  (1 << 9) |
  (1 << 8) |
  (1 << 5) |
  (1 << 2) |
  (1 << 0);
const G15_MASK = (1 << 14) | (1 << 12) | (1 << 10) | (1 << 4) | (1 << 1);

function bchDigit(data: number): number {
  let digit = 0;
  let value = data;
  while (value !== 0) {
    digit++;
    value >>>= 1;
  }
  return digit;
}

function bchTypeInfo(data: number): number {
  let d = data << 10;
  while (bchDigit(d) - bchDigit(G15) >= 0)
    d ^= G15 << (bchDigit(d) - bchDigit(G15));
  return ((data << 10) | d) ^ G15_MASK;
}

function bchTypeNumber(data: number): number {
  let d = data << 12;
  while (bchDigit(d) - bchDigit(G18) >= 0)
    d ^= G18 << (bchDigit(d) - bchDigit(G18));
  return (data << 12) | d;
}

function mask(pattern: number, i: number, j: number): boolean {
  switch (pattern) {
    case 0:
      return (i + j) % 2 === 0;
    case 1:
      return i % 2 === 0;
    case 2:
      return j % 3 === 0;
    case 3:
      return (i + j) % 3 === 0;
    case 4:
      return (Math.floor(i / 2) + Math.floor(j / 3)) % 2 === 0;
    case 5:
      return ((i * j) % 2) + ((i * j) % 3) === 0;
    case 6:
      return (((i * j) % 2) + ((i * j) % 3)) % 2 === 0;
    case 7:
      return (((i * j) % 3) + ((i + j) % 2)) % 2 === 0;
    default:
      throw new Error(`bad maskPattern:${pattern}`);
  }
}

type Modules = (boolean | null)[][];

/** The finder, alignment and timing patterns, version and format bits. */
function patterns(
  modules: Modules,
  typeNumber: number,
  level: number,
  test: boolean,
  pattern: number,
) {
  const count = modules.length;
  const set = (row: number, col: number, dark: boolean) => {
    const line = modules[row];
    if (line) line[col] = dark;
  };
  const get = (row: number, col: number) => modules[row]?.[col] ?? null;
  const probe = (row: number, col: number) => {
    for (let r = -1; r <= 7; r++) {
      if (row + r <= -1 || count <= row + r) continue;
      for (let c = -1; c <= 7; c++) {
        if (col + c <= -1 || count <= col + c) continue;
        set(
          row + r,
          col + c,
          (r >= 0 && r <= 6 && (c === 0 || c === 6)) ||
            (c >= 0 && c <= 6 && (r === 0 || r === 6)) ||
            (r >= 2 && r <= 4 && c >= 2 && c <= 4),
        );
      }
    }
  };
  probe(0, 0);
  probe(count - 7, 0);
  probe(0, count - 7);
  const positions = PATTERN_POSITION_TABLE[typeNumber - 1] ?? [];
  for (const row of positions) {
    for (const col of positions) {
      if (get(row, col) !== null) continue;
      for (let r = -2; r <= 2; r++)
        for (let c = -2; c <= 2; c++)
          set(
            row + r,
            col + c,
            r === -2 || r === 2 || c === -2 || c === 2 || (r === 0 && c === 0),
          );
    }
  }
  for (let r = 8; r < count - 8; r++)
    if (get(r, 6) === null) set(r, 6, r % 2 === 0);
  for (let c = 8; c < count - 8; c++)
    if (get(6, c) === null) set(6, c, c % 2 === 0);
  const info = bchTypeInfo((level << 3) | pattern);
  for (let i = 0; i < 15; i++) {
    const dark = !test && ((info >> i) & 1) === 1;
    if (i < 6) set(i, 8, dark);
    else if (i < 8) set(i + 1, 8, dark);
    else set(count - 15 + i, 8, dark);
  }
  for (let i = 0; i < 15; i++) {
    const dark = !test && ((info >> i) & 1) === 1;
    if (i < 8) set(8, count - i - 1, dark);
    else if (i < 9) set(8, 15 - i - 1 + 1, dark);
    else set(8, 15 - i - 1, dark);
  }
  set(count - 8, 8, !test);
  if (typeNumber >= 7) {
    const bits = bchTypeNumber(typeNumber);
    for (let i = 0; i < 18; i++)
      set(
        Math.floor(i / 3),
        (i % 3) + count - 8 - 3,
        !test && ((bits >> i) & 1) === 1,
      );
    for (let i = 0; i < 18; i++)
      set(
        (i % 3) + count - 8 - 3,
        Math.floor(i / 3),
        !test && ((bits >> i) & 1) === 1,
      );
  }
}

/** `mapData()`: the codewords up and down the columns, masked. */
function mapData(modules: Modules, data: number[], pattern: number) {
  const count = modules.length;
  let inc = -1;
  let row = count - 1;
  let bitIndex = 7;
  let byteIndex = 0;
  for (let col = count - 1; col > 0; col -= 2) {
    if (col === 6) col--;
    for (;;) {
      for (let c = 0; c < 2; c++) {
        const line = modules[row];
        if (line && line[col - c] === null) {
          let dark =
            byteIndex < data.length &&
            ((at(data, byteIndex) >>> bitIndex) & 1) === 1;
          if (mask(pattern, row, col - c)) dark = !dark;
          line[col - c] = dark;
          bitIndex--;
          if (bitIndex === -1) {
            byteIndex++;
            bitIndex = 7;
          }
        }
      }
      row += inc;
      if (row < 0 || count <= row) {
        row -= inc;
        inc = -inc;
        break;
      }
    }
  }
}

function build(
  typeNumber: number,
  level: number,
  data: number[],
  test: boolean,
  pattern: number,
): Modules {
  const count = typeNumber * 4 + 17;
  const modules: Modules = Array.from({ length: count }, () =>
    new Array<boolean | null>(count).fill(null),
  );
  patterns(modules, typeNumber, level, test, pattern);
  mapData(modules, data, pattern);
  return modules;
}

function lostPoint(modules: Modules): number {
  const count = modules.length;
  const dark = (row: number, col: number) => modules[row]?.[col] === true;
  let lost = 0;
  for (let row = 0; row < count; row++) {
    for (let col = 0; col < count; col++) {
      let same = 0;
      const here = dark(row, col);
      for (let r = -1; r <= 1; r++) {
        if (row + r < 0 || count <= row + r) continue;
        for (let c = -1; c <= 1; c++) {
          if (col + c < 0 || count <= col + c) continue;
          if (r === 0 && c === 0) continue;
          if (here === dark(row + r, col + c)) same++;
        }
      }
      if (same > 5) lost += 3 + same - 5;
    }
  }
  for (let row = 0; row < count - 1; row++) {
    for (let col = 0; col < count - 1; col++) {
      const n = [
        dark(row, col),
        dark(row + 1, col),
        dark(row, col + 1),
        dark(row + 1, col + 1),
      ].filter(Boolean).length;
      if (n === 0 || n === 4) lost += 3;
    }
  }
  const run = (get: (i: number) => boolean) =>
    get(0) && !get(1) && get(2) && get(3) && get(4) && !get(5) && get(6);
  for (let row = 0; row < count; row++)
    for (let col = 0; col < count - 6; col++)
      if (run((i) => dark(row, col + i))) lost += 40;
  for (let col = 0; col < count; col++)
    for (let row = 0; row < count - 6; row++)
      if (run((i) => dark(row + i, col))) lost += 40;
  let darkCount = 0;
  for (let col = 0; col < count; col++)
    for (let row = 0; row < count; row++) if (dark(row, col)) darkCount++;
  lost += (Math.abs((100 * darkCount) / count / count - 50) / 5) * 10;
  return lost;
}

/** `qrcode(0, level); addData(text); make()`: the module matrix, dark as true. */
export function qrModules(text: string, level: number = Level.M): boolean[][] {
  let typeNumber: number;
  for (typeNumber = 1; typeNumber < 40; typeNumber++) {
    const total = rsBlocks(typeNumber, level).reduce(
      (sum, block) => sum + block.dataCount,
      0,
    );
    const buffer = new BitBuffer();
    writeData(buffer, text, typeNumber);
    if (buffer.length <= total * 8) break;
  }
  const data = createData(typeNumber, level, text);
  let best = 0;
  let minLost = 0;
  for (let pattern = 0; pattern < 8; pattern++) {
    const lost = lostPoint(build(typeNumber, level, data, true, pattern));
    if (pattern === 0 || minLost > lost) {
      minLost = lost;
      best = pattern;
    }
  }
  return build(typeNumber, level, data, false, best).map((line) =>
    line.map((cell) => cell === true),
  );
}
