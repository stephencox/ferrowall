import { render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { stubFetch } from "../../test/recorded";
import { CoreLicense } from "./license";

afterEach(() => vi.unstubAllGlobals());

function shell(product: Record<string, string>) {
  stubFetch(({ url }) =>
    url === "/ferrowall/shell"
      ? new Response(JSON.stringify({ user: "root", product }), { status: 200 })
      : new Response("", { status: 404 }),
  );
}

const OPNSENSE = {
  name: "OPNsense",
  website: "https://opnsense.org/",
  copyright_years: "2014-2026",
  copyright_owner: "Deciso B.V.",
};

test("the license names the product as the box does", async () => {
  shell(OPNSENSE);
  render(<CoreLicense />);
  const product = await screen.findByRole("link", { name: "OPNsense®" });
  expect(product).toHaveAttribute("href", "https://opnsense.org/");
  expect(
    screen.getByText(/is Copyright © 2014-2026 Deciso B\.V\./),
  ).toBeVisible();
  expect(screen.getByText(/THIS SOFTWARE IS PROVIDED "AS IS"/)).toBeVisible();
  expect(screen.getByRole("link", { name: "FreeBSD" })).toHaveAttribute(
    "href",
    "https://www.freebsd.org/",
  );
  expect(screen.getByRole("link", { name: "pfSense®" })).toHaveAttribute(
    "href",
    "http://www.pfsense.org",
  );
  expect(screen.getByRole("link", { name: "m0n0wall®" })).toHaveAttribute(
    "href",
    "http://m0n0.ch/wall",
  );
  expect(screen.getByRole("link", { name: "here" })).toHaveAttribute(
    "href",
    "/ui/core/firmware#packages",
  );
  expect(screen.queryByText(/copyright © Deciso B\.V\. All rights/)).toBeNull();
});

test("a renamed product says it is based on OPNsense", async () => {
  shell({ ...OPNSENSE, name: "LabWall", website: "https://example.com/" });
  render(<CoreLicense />);
  expect(await screen.findByRole("link", { name: "LabWall" })).toHaveAttribute(
    "href",
    "https://example.com/",
  );
  expect(screen.getByText(/LabWall is based on/)).toBeVisible();
  expect(screen.getByRole("link", { name: "OPNsense®" })).toHaveAttribute(
    "href",
    "https://opnsense.org/",
  );
});
