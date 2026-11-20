import { expect, test } from "vitest";
import { qrModules } from "./qr";
import golden from "./test/qr-golden.json";

test("the QR code is the stock page's, module for module", () => {
  const recorded = golden as Record<string, string[]>;
  for (const [text, rows] of Object.entries(recorded)) {
    const ours = qrModules(text).map((row) =>
      row.map((dark) => (dark ? "1" : "0")).join(""),
    );
    expect(ours, text).toEqual(rows);
  }
});
