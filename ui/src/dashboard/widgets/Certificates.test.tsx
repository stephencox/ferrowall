import { screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { Certificates } from "./Certificates";

const NOW = new Date("2026-12-08T00:00:00Z");
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const CAS = "/api/trust/ca/search";
const CERTS = "/api/trust/cert/search";
const TRANSLATIONS = {
  title: "Certificates",
  noitems: "No certificates to display.",
  expired: "Expired",
  valid: "Valid",
  expiresin: "Expires in",
  expiredon: "Expired on",
  days: "days",
  hiddenitems: "Hidden Certificates",
};
const DAY = 24 * 60 * 60;
const at = (days: number) =>
  String(Math.floor(NOW.getTime() / 1000) + days * DAY);
const item = (uuid: string, descr: string, days: number, more = {}) => ({
  uuid,
  descr,
  commonname: `${descr}.lab`,
  valid_to: at(days),
  ...more,
});
const date = (days: number) =>
  new Date(Number(at(days)) * 1000).toLocaleDateString(undefined);

test("sorted by expiry with their state", async () => {
  renderWidget(
    Certificates,
    {
      [CAS]: { rows: [item("ca-1", "Root", 100)] },
      [CERTS]: {
        rows: [
          item("cert-1", "Soon", 10),
          item("cert-2", "Gone", -1),
          item("legacyref", "Legacy", 200),
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("link", { name: "Root" });
  const rows = screen.getAllByRole("row");
  expect(rows.map((row) => within(row).getByRole("link").textContent)).toEqual([
    "Gone",
    "Soon",
    "Root",
    "Legacy",
  ]);
  const [gone, soon, root, legacy] = [0, 1, 2, 3].map(
    (index) => rows[index] as HTMLElement,
  ) as [HTMLElement, HTMLElement, HTMLElement, HTMLElement];
  expect(within(gone).getByRole("img", { name: "Expired" })).toHaveClass(
    "MuiSvgIcon-colorError",
  );
  expect(gone.textContent).toContain(`Expired on ${date(-1)}`);
  expect(within(soon).getByRole("img", { name: "Valid" })).toHaveClass(
    "MuiSvgIcon-colorWarning",
  );
  expect(soon.textContent).toContain(`Expires in 10 days, ${date(10)}`);
  expect(within(root).getByRole("img", { name: "Valid" })).toHaveClass(
    "MuiSvgIcon-colorSuccess",
  );
  expect(root.textContent).toContain("Root.lab");
  expect(within(root).getByRole("link")).toHaveAttribute(
    "href",
    "/ui/trust/ca#edit=ca-1",
  );
  expect(within(legacy).getByRole("link")).toHaveAttribute(
    "href",
    "/ui/trust/cert#search=legacyref",
  );
  expect(within(root).getByRole("link")).toHaveAttribute("target", "_blank");
  expect(Certificates.tickTimeout).toBe(180);
  expect(Certificates.maxHeight).toBe(650);
  expect(Certificates.optionsFrom).toEqual([CAS, CERTS]);
});

test("the box's certificates", async () => {
  renderWidget(
    Certificates,
    {
      [CAS]: JSON.parse(recording("trust_ca_search").body) as unknown,
      [CERTS]: JSON.parse(recording("trust_cert_search").body) as unknown,
    },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("link", { name: "Lab OCSP signer" });
  expect(screen.getByRole("link", { name: "Lab OCSP signer" })).toHaveAttribute(
    "href",
    "/ui/trust/ca#search=%3Cuuid%3E",
  );
});

test("a certificate's description is text", async () => {
  renderWidget(
    Certificates,
    {
      [CAS]: { rows: [] },
      [CERTS]: { rows: [item("c-1", "a&amp;b &lt;i&gt;", 50)] },
    },
    { translations: TRANSLATIONS },
  );
  const link = await screen.findByRole("link", { name: "a&b <i>" });
  expect(link.querySelector("i")).toBeNull();
});

test("hidden ones aren't listed", async () => {
  renderWidget(
    Certificates,
    {
      [CAS]: { rows: [item("ca-1", "Root", 100)] },
      [CERTS]: { rows: [item("c-1", "Server", 50)] },
    },
    {
      translations: TRANSLATIONS,
      config: { hiddenItems: ["c-1", "gone-9"] },
    },
  );
  await screen.findByRole("link", { name: "Root" });
  expect(screen.queryByRole("link", { name: "Server" })).toBeNull();
});

test("none says so", async () => {
  renderWidget(
    Certificates,
    {
      [CAS]: JSON.parse(recording("trust_ca_search_empty").body) as unknown,
      [CERTS]: { rows: [] },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText(TRANSLATIONS.noitems)).toBeVisible();
  expect(screen.queryByRole("link")).toBeNull();
});

test("the options", () => {
  expect(
    Certificates.options?.(TRANSLATIONS, [
      { rows: [item("ca-1", "Root", 1)] },
      {
        rows: [
          item("c-1", "Server", 1),
          item("c-2", "Bare", 1, { commonname: "" }),
        ],
      },
    ]),
  ).toEqual({
    hiddenItems: {
      title: "Hidden Certificates",
      type: "select_multiple",
      options: [
        { value: "ca-1", label: "Root" },
        { value: "c-1", label: "Server.lab" },
        { value: "c-2", label: "Bare" },
      ],
      default: [],
    },
  });
});
