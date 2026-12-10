// Records ui/src/test/qr-golden.json from the stock GUI's own QR library (26.7.10:
// www/js/qrcode.js with qrcode_UTF8.js, as the Users and WireGuard pages load them, and
// jquery.qrcode.js's level M), module for module, for each text below.
//   node tools/goldens/qr_golden.mjs <extracted /usr/local/opnsense/www/js> > ui/src/test/qr-golden.json
//   (cd ui && npx prettier --write src/test/qr-golden.json)   # as `npm run lint` checks it
import { readFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";

const dir = process.argv[2];
const context = vm.createContext({});
for (const file of ["qrcode.js", "qrcode_UTF8.js"])
  vm.runInContext(readFileSync(join(dir, file), "utf8"), context, {
    filename: file,
  });

const TEXTS = [
  "otpauth://totp/alice@labgate.internal?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=OPNsense&image=https://docs.opnsense.org/_static/favicon.png",
  "otpauth://totp/root@OPNsense.localdomain?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=OPNsense",
  "hello",
  "[Interface]\nPrivateKey = lab\n# Café ✓ ünïcode",
];

const golden = {};
for (const text of TEXTS) {
  const qr = context.qrcode(0, "M");
  qr.addData(text);
  qr.make();
  const count = qr.getModuleCount();
  golden[text] = Array.from({ length: count }, (_, row) =>
    Array.from({ length: count }, (_, col) =>
      qr.isDark(row, col) ? "1" : "0",
    ).join(""),
  );
}
process.stdout.write(`${JSON.stringify(golden, null, 1)}\n`);
