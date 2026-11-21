import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { Interfaces } from "./interfaces";

const PAGE = "/ferrowall/www/interfaces.php";

const pconfig = {
  if: "vtnet1",
  descr: "LABSTATIC",
  enable: false,
  lock: true,
  blockpriv: false,
  blockbogons: false,
  gateway_interface: false,
  promisc: false,
  spoofmac: null,
  mtu: null,
  mss: null,
  ipaddr: null,
  subnet: null,
  gateway: null,
  ipaddrv6: null,
  subnetv6: null,
  gatewayv6: null,
  hw_settings_overwrite: null,
  disablevlanhwfilter: null,
  type: "none",
  type6: "none",
  "track6-prefix-id--hex": "0",
};

function page(dirty: boolean) {
  return {
    if: "opt1",
    pconfig,
    types4: [
      ["none", "None"],
      ["staticv4", "Static IPv4"],
      ["dhcp", "DHCP"],
    ],
    types6: [
      ["none", "None"],
      ["staticv6", "Static IPv6"],
    ],
    gateways4: [],
    gateways6: [],
    media: ["autoselect"],
    hardware: true,
    mymac: null,
    pppid: 1,
    dirty,
  };
}

function serve() {
  let dirty = false;
  return stubFetch(({ url, method }) => {
    if (method === "GET" && url === `${PAGE}?if=opt1`)
      return new Response(JSON.stringify(page(dirty)));
    if (method === "GET" && url === `${PAGE}?if=nope`)
      return new Response(
        JSON.stringify({ redirect: "/ui/interfaces/assignment" }),
      );
    if (method === "POST") {
      dirty = true;
      return new Response(
        JSON.stringify({
          result: "saved",
          location: "/interfaces.php?if=opt1",
          failed_steps: [],
        }),
      );
    }
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) =>
  sent
    .filter((request) => request.method === "POST")
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

beforeEach(() =>
  window.history.replaceState({}, "", "/interfaces.php?if=opt1"),
);

test("the interface page saves a static address and applies", async () => {
  const sent = serve();
  render(<Interfaces />);
  expect(await screen.findByLabelText("Description")).toHaveValue("LABSTATIC");
  expect(screen.getByText("vtnet1")).toBeVisible();
  // Settings show once the interface is enabled, as the page's script shows them.
  expect(screen.queryByText("Generic configuration")).toBeNull();
  await userEvent.click(screen.getByLabelText("Enable Interface"));
  expect(screen.getByText("Generic configuration")).toBeVisible();
  expect(screen.getByText("Hardware settings")).toBeVisible();
  expect(screen.queryByText("Static IPv4 configuration")).toBeNull();
  await userEvent.selectOptions(
    screen.getByLabelText("IPv4 Configuration Type"),
    "staticv4",
  );
  expect(screen.getByText("Static IPv4 configuration")).toBeVisible();
  await userEvent.type(screen.getByLabelText("IPv4 address"), "192.0.2.10");
  await userEvent.selectOptions(
    screen.getByLabelText("Subnet bit count"),
    "24",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent)).toHaveLength(1));
  expect(posted(sent)[0]).toMatchObject({
    if: "opt1",
    enable: "yes",
    lock: "yes",
    descr: "LABSTATIC",
    type: "staticv4",
    ipaddr: "192.0.2.10",
    subnet: "24",
    gateway: "none",
    type6: "none",
    Submit: "Save",
  });
  expect(posted(sent)[0]).not.toHaveProperty("blockpriv");
  // Saved: the page again, now with its Apply.
  expect(
    await screen.findByText(/The LABSTATIC configuration has been changed\./),
  ).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply changes" }));
  await waitFor(() => expect(posted(sent)).toHaveLength(2));
  expect(posted(sent)[1]).toEqual({ apply: "Apply changes", if: "opt1" });
});

test("an interface that isn't assigned goes to the assignments", async () => {
  serve();
  window.history.replaceState({}, "", "/interfaces.php?if=nope");
  render(<Interfaces />);
  await waitFor(() =>
    expect(window.location.pathname).toBe("/ui/interfaces/assignment"),
  );
});
