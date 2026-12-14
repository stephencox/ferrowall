import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { QrCode } from "./QrCode";

test("text too long for a QR code draws nothing instead of failing", () => {
  // jquery.qrcode throws from its change handler and leaves the box empty; the page lives.
  // Level M holds 2331 bytes (26.7.10; H held 1273).
  render(
    <QrCode text={"AllowedIPs = 10.0.0.0/8, ".repeat(120)} label="QR code" />,
  );
  expect(screen.queryByRole("img", { name: "QR code" })).toBeNull();
});

test("text that fits draws its code", () => {
  render(<QrCode text="[Interface]" label="QR code" />);
  expect(screen.getByRole("img", { name: "QR code" })).toBeVisible();
});

test("a cell size draws each module that many pixels, margin included", () => {
  // "[Interface]" is a 21-module code: 29 modules with the margin.
  render(<QrCode text="[Interface]" label="QR code" cell={3} />);
  const code = screen.getByRole("img", { name: "QR code" });
  expect(code).toHaveAttribute("width", "87");
  expect(code).toHaveAttribute("height", "87");
});

test("without a cell size the code is 256 pixels, as jquery.qrcode draws it", () => {
  render(<QrCode text="[Interface]" label="QR code" />);
  expect(screen.getByRole("img", { name: "QR code" })).toHaveAttribute(
    "width",
    "256",
  );
});
