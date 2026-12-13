import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { mediaStyle } from "../test/phone";
import { stubFetch, type Sent } from "../test/recorded";
import { SystemGeneral } from "./system_general";

const PAGE = "/ferrowall/www/system_general.php";

const page = {
  pconfig: {
    dnsallowoverride: true,
    dnsallowoverride_exclude: [],
    dnslocalhost: false,
    dnssearchdomain: ["lab.internal"],
    domain: "internal",
    hostname: "labgate",
    language: null,
    prefer_ipv4: false,
    theme: "opnsense",
    timezone: "Etc/UTC",
    picture: null,
    gw_switch_default: false,
    dns1: "192.0.2.53",
    dns1gw: "none",
    ...Object.fromEntries(
      [2, 3, 4, 5, 6, 7, 8].flatMap((n) => [
        [`dns${String(n)}`, null],
        [`dns${String(n)}gw`, "none"],
      ]),
    ),
  },
  timezones: ["Etc/UTC", "Pacific/Auckland"],
  languages: { en_US: "English", de_DE: "German" },
  themes: ["opnsense"],
  gateways: [{ name: "GW4", label: "GW4 - lan - 10.0.2.1" }],
  interfaces: [{ name: "lan", descr: "LAN" }],
};

function serve(saved: unknown) {
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(JSON.stringify(page), { status: 200 });
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify(saved), { status: 200 });
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) => {
  const post = sent.find(
    ({ url, method }) => url === PAGE && method === "POST",
  );
  return JSON.parse(post?.body ?? "{}") as Record<string, unknown>;
};

test("the general page shows and saves", async () => {
  const sent = serve({
    result: "saved",
    savemsg: "The changes have been applied successfully.",
    failed_steps: [],
  });
  render(<SystemGeneral />);
  const hostname = await screen.findByLabelText("Hostname");
  expect(hostname).toHaveValue("labgate");
  expect(screen.getByLabelText("Domain")).toHaveValue("internal");
  expect(screen.getByLabelText("Time zone")).toHaveValue("Etc/UTC");
  // No language stored: the first offered shows, and is what a save sends.
  expect(screen.getByLabelText("Language")).toHaveValue("en_US");
  expect(screen.getByLabelText("DNS server 1")).toHaveValue("192.0.2.53");
  expect(screen.getByText("lab.internal")).toBeVisible();
  // The empty exclusion list says so, as the stock selectpicker does.
  expect(screen.getByText("Nothing selected")).toBeVisible();
  await userEvent.clear(hostname);
  await userEvent.type(hostname, "fw2");
  await userEvent.selectOptions(screen.getByLabelText("Use gateway 1"), "GW4");
  await userEvent.click(
    screen.getByLabelText("Prefer to use IPv4 even if IPv6 is available"),
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText("The changes have been applied successfully."),
  ).toBeVisible();
  const body = posted(sent);
  expect(body).toMatchObject({
    hostname: "fw2",
    domain: "internal",
    timezone: "Etc/UTC",
    language: "en_US",
    theme: "opnsense",
    dns1: "192.0.2.53",
    dns1gw: "GW4",
    dns2: "",
    dns2gw: "none",
    prefer_ipv4: "yes",
    dnsallowoverride: "yes",
    dnssearchdomain: ["lab.internal"],
  });
  // An unticked box is left out, as a form leaves it out.
  expect(body).not.toHaveProperty("dnslocalhost");
  // The page is read again after the save.
  await waitFor(() =>
    expect(
      sent.filter(({ url, method }) => url === PAGE && method === "GET"),
    ).toHaveLength(2),
  );
});

test("the general page shows phps messages", async () => {
  serve({
    result: "failed",
    input_errors: [
      "The field Domain is required.",
      "The selected time zone is invalid.",
    ],
  });
  render(<SystemGeneral />);
  await screen.findByLabelText("Hostname");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("The following input errors were detected:");
  const items = within(alert).getAllByRole("listitem");
  expect(items.map((item) => item.textContent)).toEqual([
    "The field Domain is required.",
    "The selected time zone is invalid.",
  ]);
});

test("a step that failed after the save is said so", async () => {
  serve({
    result: "saved",
    savemsg: "The changes have been applied successfully.",
    failed_steps: ["pluginctl -c dns_reload"],
  });
  render(<SystemGeneral />);
  await screen.findByLabelText("Hostname");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByText(/pluginctl -c dns_reload/)).toBeVisible();
});

test("the Save row sticks to the bottom below md, and only there", async () => {
  serve({});
  render(<SystemGeneral />);
  const save = await screen.findByRole("button", { name: "Save" });
  const bar = save.closest("[data-actionbar]");
  expect(mediaStyle(bar, "max-width:899.95px")).toContain("position: sticky");
  expect(mediaStyle(bar, "min-width:900px")).not.toContain("sticky");
});
