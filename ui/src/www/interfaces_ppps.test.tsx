import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { cardsOf, grids, phone } from "../test/phone";
import { stubFetch, type Sent } from "../test/recorded";
import { InterfacesPpps, InterfacesPppsEdit } from "./interfaces_ppps";

const LIST = "/ferrowall/www/interfaces_ppps.php";
const EDIT = "/ferrowall/www/interfaces_ppps_edit.php";
const PROVIDERS = "/getserviceproviders.php";

const recorded = import.meta.glob<{
  body: Record<string, string> | null;
  answer: string;
}>("../../../crates/ferrowall-api/testdata/legacy/providers_*.json", {
  eager: true,
  import: "default",
});

/** The stock endpoint's recorded answer to the same request. */
function provider(body: string | undefined): string {
  const asked = Object.fromEntries(new URLSearchParams(body ?? ""));
  const found = Object.values(recorded).find(
    (record) => JSON.stringify(record.body ?? {}) === JSON.stringify(asked),
  );
  if (!found) throw new Error(`no recording for ${body ?? "GET"}`);
  return found.answer;
}

const empty = {
  ptpid: "0",
  type: null,
  username: null,
  idletimeout: null,
  descr: null,
  simpin: null,
  "pin-wait": null,
  apn: null,
  apnum: null,
  phone: null,
  "connect-timeout": null,
  provider: null,
  hostuniq: null,
  mtu: [],
  mru: [],
  mrru: [],
  bandwidth: [],
  localip: [],
  gateway: [],
  subnet: [],
  ports: [],
  remotenet: [],
  ondemand: false,
  shortseq: false,
  acfcomp: false,
  protocomp: false,
  vjcomp: false,
  tcpmssfix: false,
  password: null,
  initstr: null,
};

const edit = {
  ppps: [
    {
      ...empty,
      type: "pppoe",
      username: "lab",
      descr: "Lab PPPoE",
      provider: "",
      ports: ["vtnet2"],
      mtu: [""],
      mru: [""],
      mrru: [""],
      bandwidth: [""],
      password: "lab-ppp-secret",
    },
  ],
  new: { ...empty, ptpid: "1" },
  serial: [{ port: "/dev/cuau0", descr: "" }],
  ports: [
    { port: "vtnet0", mac: "52:54:00:12:34:56" },
    { port: "vtnet1", mac: "52:54:00:12:34:57" },
    { port: "vtnet2", mac: "52:54:00:12:34:58" },
    { port: "lan", mac: null },
  ],
  types: [
    ["ppp", "PPP"],
    ["pppoe", "PPPoE"],
    ["pptp", "PPTP"],
    ["l2tp", "L2TP"],
  ],
};

function serve(answer: unknown = { result: "saved", savemsg: null }) {
  return stubFetch(({ url, method, body }) => {
    if (url === LIST && method === "GET")
      return new Response(
        JSON.stringify({
          ppps: [{ id: 0, if: "pppoe0", ports: "vtnet2", descr: "Lab PPPoE" }],
        }),
      );
    if (url.startsWith(EDIT) && method === "GET") {
      // The page's own pick: the link `?id=` names, or a new one.
      const id = new URLSearchParams(url.slice(EDIT.length)).get("id");
      const { ppps, new: fresh, ...rest } = edit;
      const link = id === null ? undefined : ppps[Number(id)];
      return new Response(
        JSON.stringify({
          ...rest,
          id: link ? Number(id) : null,
          pconfig: link ?? fresh,
        }),
      );
    }
    if (url === PROVIDERS)
      return new Response(provider(method === "POST" ? body : undefined));
    if (method === "POST") return new Response(JSON.stringify(answer));
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  JSON.parse(
    sent
      .filter((request) => request.url === url && request.method === "POST")
      .at(-1)?.body ?? "{}",
  ) as Record<string, unknown>;

beforeEach(() => window.history.replaceState({}, "", "/interfaces_ppps.php"));

test("the ppp pages add and edit a pppoe link", async () => {
  const sent = serve();
  const { unmount } = render(<InterfacesPpps />);
  const row = (await screen.findByText("pppoe0")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText("vtnet2")).toBeVisible();
  expect(within(row).getByRole("link", { name: "Edit" })).toHaveAttribute(
    "href",
    "/interfaces_ppps_edit.php?id=0",
  );
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText(
      "Do you really want to delete this PPP interface?",
    ),
  ).toBeVisible();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posted(sent, LIST)).toEqual({ action: "del", id: "0" }),
  );
  unmount();

  window.history.replaceState({}, "", "/interfaces_ppps_edit.php");
  render(<InterfacesPppsEdit />);
  const type = await screen.findByLabelText("Link Type");
  // The stock picker's placeholder while no port is chosen.
  expect(screen.getByText("Nothing selected")).toBeVisible();
  await userEvent.selectOptions(type, "pppoe");
  const ports = screen.getByLabelText("Link interface(s)");
  // PPPoE runs over interfaces, not the serial ports.
  expect(within(ports).queryByRole("option", { name: /cuau0/ })).toBeNull();
  await userEvent.selectOptions(ports, "vtnet1");
  await userEvent.type(screen.getByLabelText("Username"), "second");
  await userEvent.type(screen.getByLabelText("Password"), "second-ppp-secret");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, EDIT).type).toBe("pppoe"));
  expect(posted(sent, EDIT)).toMatchObject({
    type: "pppoe",
    ports: ["vtnet1"],
    username: "second",
    password: "second-ppp-secret",
    ptpid: "1",
    localip: [""],
    // 26.7.10: subnets 0-32 (the first, 0, posted when untouched) and the remote's.
    subnet: ["0"],
    gateway: [""],
    remotenet: ["0"],
    mtu: [""],
    Submit: "Save",
  });
  expect(posted(sent, EDIT)).not.toHaveProperty("id");
  expect(posted(sent, EDIT)).not.toHaveProperty("ondemand");
  await waitFor(() =>
    expect(window.location.pathname).toBe("/interfaces_ppps.php"),
  );
});

test("editing a link keeps its id and a modem fills from its provider", async () => {
  const sent = serve();
  window.history.replaceState({}, "", "/interfaces_ppps_edit.php?id=0");
  const { unmount } = render(<InterfacesPppsEdit />);
  expect(await screen.findByLabelText("Username")).toHaveValue("lab");
  expect(screen.getByLabelText("Password")).toHaveValue("lab-ppp-secret");
  // Each chosen port's address rows, as the stock form draws them.
  expect(screen.getByText("Local IP (vtnet2)")).toBeVisible();
  expect(screen.getByText("Remote IP (vtnet2)")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, EDIT).id).toBe("0"));
  expect(posted(sent, EDIT)).toMatchObject({ ports: ["vtnet2"], ptpid: "0" });
  unmount();

  window.history.replaceState({}, "", "/interfaces_ppps_edit.php");
  render(<InterfacesPppsEdit />);
  await userEvent.selectOptions(
    await screen.findByLabelText("Link Type"),
    "ppp",
  );
  const country = await screen.findByLabelText("Country:");
  await waitFor(() =>
    expect(
      within(country).getByRole("option", { name: "New Zealand" }),
    ).toBeTruthy(),
  );
  await userEvent.selectOptions(country, "NZ");
  const providerList = await screen.findByLabelText("Provider:");
  await waitFor(() =>
    expect(
      within(providerList).getByRole("option", { name: "Vodafone" }),
    ).toBeTruthy(),
  );
  await userEvent.selectOptions(providerList, "Vodafone");
  const plan = await screen.findByLabelText("Plan:");
  await waitFor(() =>
    expect(
      within(plan).getByRole("option", {
        name: "Unrestricted (public) - internet",
      }),
    ).toBeTruthy(),
  );
  await userEvent.selectOptions(plan, "internet");
  await waitFor(() =>
    expect(screen.getByLabelText("Phone Number")).toHaveValue("*99#"),
  );
  expect(screen.getByLabelText("Access Point Name (APN)")).toHaveValue(
    "internet",
  );
});

test("a saved link whose reconfigure fails stays on the page and says so", async () => {
  serve({
    result: "saved",
    failed_steps: ["ferrowall interfaces ppps 'opt2'"],
  });
  window.history.replaceState({}, "", "/interfaces_ppps_edit.php?id=0");
  render(<InterfacesPppsEdit />);
  await userEvent.click(await screen.findByRole("button", { name: "Save" }));
  expect(
    await screen.findByText(/ferrowall interfaces ppps 'opt2'/),
  ).toBeVisible();
  expect(window.location.pathname).toBe("/interfaces_ppps_edit.php");
});

test("on a phone the links are cards: a tap edits, Delete asks as a desktop does", async () => {
  phone();
  const sent = serve();
  render(<InterfacesPpps />);
  await screen.findByText("pppoe0");
  expect(document.querySelector("table")).toBeNull();
  const [card] = cardsOf(grids()[0]);
  if (!card) throw new Error("no card");
  expect(card).toHaveTextContent("vtnet2");
  // The header's Add is kept above the cards.
  expect(screen.getByRole("link", { name: "Add" })).toHaveAttribute(
    "href",
    "/interfaces_ppps_edit.php",
  );
  await userEvent.click(within(card).getByRole("button", { name: "Actions" }));
  expect(
    screen.getAllByRole("menuitem").map((item) => item.textContent),
  ).toEqual(["Edit", "Delete"]);
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText(
      "Do you really want to delete this PPP interface?",
    ),
  ).toBeVisible();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posted(sent, LIST)).toEqual({ action: "del", id: "0" }),
  );
  await userEvent.click(screen.getByText(/pppoe0/));
  expect(window.location.pathname + window.location.search).toBe(
    "/interfaces_ppps_edit.php?id=0",
  );
});
