import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { OpenVpnExport } from "./export";

const API = "/api/openvpn/export/";

function serve(providers?: string) {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`openvpn_export_${name}`).body, { status: 200 });
    const path = decodeURIComponent(url).replace(/\/$/, "");
    if (path === "/ferrowall/forms/OPNsense/OpenVPN/export_options")
      return new Response(
        JSON.stringify(recordedForm("OPNsense/OpenVPN/export_options")),
        { status: 200 },
      );
    if (path === `${API}providers`)
      return providers === undefined
        ? ok("providers")
        : new Response(providers, { status: 200 });
    if (path === `${API}templates`) return ok("templates");
    if (path === `${API}accounts/<uuid>`) return ok("accounts");
    if (path.startsWith(`${API}download/`) && method === "POST")
      return ok("download_plain");
    return new Response("", { status: 404 });
  });
}

const downloads = (sent: Sent[]) =>
  sent.filter(
    (request) =>
      request.url.includes("/download/") && request.method === "POST",
  );

test("the export page offers the accounts of the chosen server", async () => {
  const sent = serve();
  render(<OpenVpnExport />);
  const user = (
    await screen.findAllByText("lab_ovpn_user", { selector: "td" })
  )[0]?.closest("tr");
  if (!user) throw new Error("no account row");
  // The server's presets fill the form; File Only offers no PKCS#12 password.
  expect(screen.getByLabelText("Hostname")).toHaveValue("vpn.lab.internal");
  expect(screen.getByLabelText("Export type")).toHaveValue("PlainOpenVPN");
  expect(screen.getByLabelText("Use random local port")).toBeChecked();
  expect(screen.queryByLabelText("P12 Password/confirm")).toBeNull();
  await userEvent.click(within(user).getByRole("button", { name: "Download" }));
  await waitFor(() => expect(downloads(sent)).toHaveLength(1));
  const [request] = downloads(sent);
  expect(decodeURIComponent(request?.url ?? "").replace(/\/$/, "")).toBe(
    `${API}download/<uuid>/6b10000000e02`,
  );
  expect(JSON.parse(request?.body ?? "{}")).toMatchObject({
    openvpn_export: {
      servers: "<uuid>",
      template: "PlainOpenVPN",
      hostname: "vpn.lab.internal",
      local_port: "1195",
      random_local_port: "1",
      validate_server_cn: "1",
      cryptoapi: "0",
    },
  });
  // An archive offers the password, hidden while the Windows store is used.
  await userEvent.selectOptions(
    screen.getByLabelText("Export type"),
    "ArchiveOpenVPN",
  );
  expect(screen.getByLabelText("P12 Password/confirm")).toBeVisible();
  await userEvent.click(
    screen.getByLabelText("Windows Certificate System Store"),
  );
  expect(screen.queryByLabelText("P12 Password/confirm")).toBeNull();
});

test("with no server the server select reads Nothing selected", async () => {
  const sent = serve("[]");
  render(<OpenVpnExport />);
  await screen.findByLabelText("Remote Access Server");
  expect(screen.getByText("Nothing selected")).toBeVisible();
  expect(sent.some((request) => request.url.includes("/accounts/"))).toBe(
    false,
  );
});

test("the accounts search filters the rows", async () => {
  serve();
  render(<OpenVpnExport />);
  await screen.findAllByText("lab_ovpn_user", { selector: "td" });
  await userEvent.type(screen.getByPlaceholderText("Search"), "server");
  expect(screen.queryByText("lab_ovpn_user", { selector: "td" })).toBeNull();
  expect(screen.getByText("lab_ovpn_server")).toBeVisible();
});

test("on a phone the accounts are cards, Download on each", async () => {
  phone();
  const sent = serve();
  render(<OpenVpnExport />);
  await waitFor(() => expect(cardsOf(grids()[0]).length).toBeGreaterThan(0));
  const [list] = grids();
  expect(list?.querySelector("table")).toBeNull();
  const first = cardsOf(list).find((card) =>
    card.textContent?.includes("lab_ovpn_user"),
  );
  if (!first) throw new Error("no account card");
  // The download button is in the card, not behind its Actions menu.
  await userEvent.click(
    within(first).getByRole("button", { name: "Download" }),
  );
  await waitFor(() => expect(downloads(sent)).toHaveLength(1));
});
