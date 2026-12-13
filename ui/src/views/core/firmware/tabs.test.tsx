import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Profiler } from "react";
import { expect, test, vi } from "vitest";
import { firmwareAnswer } from "../../../test/recorded";
import { posted, serveRecorded } from "../../../test/serve";
import { CoreFirmware } from "../firmware";
import { Controller, type Info, type Package } from "./controller";
import { PackagesTab } from "./tabs";

const API = "/api/core/firmware/";
const json = (value: unknown) => () => JSON.stringify(value);

/** The page's recorded answers, on a box with no action running. `info` replaces the
 * recorded packages. */
function serve(info: unknown = firmwareAnswer("info_configured")) {
  return serveRecorded(
    { [`${API}get`]: "firmware_get" },
    {
      [`${API}get_options`]: json(firmwareAnswer("options")),
      [`${API}info`]: json(info),
      [`${API}running`]: json({ status: "ready" }),
      [`${API}upgradestatus`]: json(firmwareAnswer("upgradestatus_done")),
      [`${API}status`]: json(firmwareAnswer("status_updates")),
      [`${API}check`]: json(firmwareAnswer("check")),
      // No changelog text: the target's changelog opens no dialog over the list.
      [`${API}changelog/*`]: json(firmwareAnswer("changelog_empty")),
      [`${API}install/*`]: json(firmwareAnswer("install")),
    },
  );
}

/** `matchMedia` answering MUI's queries as a phone (below `sm`) does. */
function phone() {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: () => undefined,
    removeListener: () => undefined,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    dispatchEvent: () => false,
  }));
}

const panel = () => screen.getByRole("tabpanel");
const cards = () => panel().querySelectorAll<HTMLElement>("[data-card]");

function cardOf(name: string) {
  const card = within(panel())
    .getByText(name)
    .closest<HTMLElement>("[data-card]");
  if (!card) throw new Error(`no card for ${name}`);
  return card;
}

/** The card's Actions menu, opened: its items' labels. */
async function actions(name: string) {
  await userEvent.click(
    within(cardOf(name)).getByRole("button", { name: "Actions" }),
  );
  const menu = await screen.findByRole("menu");
  return within(menu)
    .getAllByRole("menuitem")
    .map((item) => item.textContent);
}

test("the tab bar scrolls on a phone", async () => {
  phone();
  serve();
  render(<CoreFirmware tab="status" />);
  const bar = (await screen.findByRole("tablist")).closest(".MuiTabs-root");
  expect(bar?.querySelector(".MuiTabs-scrollableX")).not.toBeNull();
});

test("updates, plugins, packages and changelog are cards on a phone", async () => {
  phone();
  const sent = serve();
  const plugins = render(<CoreFirmware tab="plugins" />);
  await waitFor(() => expect(cards().length).toBeGreaterThan(0));
  expect(panel().querySelector("table")).toBeNull();
  // The search heading's field is a phone's too.
  expect(within(panel()).getByPlaceholderText("Name")).toBeVisible();
  expect(cardOf("os-theme-rebellion (misconfigured)")).toBeVisible();
  expect(await actions("os-theme-rebellion (misconfigured)")).toEqual([
    "Info",
    "Remove",
  ]);
  await userEvent.keyboard("{Escape}");
  expect(await actions("os-acme-client (missing)")).toEqual([
    "Info",
    "Install",
  ]);
  await userEvent.click(screen.getByRole("menuitem", { name: "Install" }));
  await waitFor(() =>
    expect(posted(sent, `${API}install/os-acme-client`)).toHaveLength(1),
  );
  plugins.unmount();

  const packages = render(<CoreFirmware tab="packages" />);
  await within(panel()).findByText("base");
  expect(cardOf("base")).toHaveTextContent("FreeBSD userland set");
  expect(panel().querySelector("table")).toBeNull();
  expect(await actions("base")).toEqual(["License", "Reinstall", "Lock"]);
  packages.unmount();

  const changelog = render(<CoreFirmware tab="changelog" />);
  await waitFor(() => expect(cards()).toHaveLength(2));
  expect(cardOf("26.7.1")).toBeVisible();
  expect(panel().querySelector("table")).toBeNull();
  changelog.unmount();

  render(<CoreFirmware tab="status" />);
  await screen.findByText("opnsense");
  await userEvent.click(
    screen.getByRole("button", { name: "Check for updates" }),
  );
  const message =
    "There are 6 updates available, total download size is 2.0GiB. This update requires a reboot.";
  expect(await within(panel()).findByText(message)).toBeVisible();
  expect(cards().length).toBeGreaterThan(0);
  expect(cardOf("curl")).toBeVisible();
  expect(panel().querySelector("table")).toBeNull();
  // The footer's buttons stay under the cards.
  expect(within(panel()).getByRole("button", { name: "Update" })).toBeVisible();
  expect(within(panel()).getByRole("button", { name: "Cancel" })).toBeVisible();
});

test("the changelog's link stays a link", async () => {
  phone();
  const info = structuredClone(firmwareAnswer("info_configured")) as Info;
  info.changelog = Array.from({ length: 20 }, (_, at) => ({
    version: `26.1.${String(at)}`,
    date: "2026-01-01",
  }));
  const sent = serve(info);
  render(<CoreFirmware tab="changelog" />);
  await waitFor(() => expect(cards()).toHaveLength(15));
  const more = within(panel()).getByRole("link", {
    name: "Click to view full changelog history.",
  });
  expect(more.tagName).toBe("A");
  await userEvent.click(more);
  await waitFor(() => expect(cards()).toHaveLength(20));
  // A row's View is in its card's Actions menu, and runs.
  expect(await actions("26.1.19")).toEqual(["View"]);
  await userEvent.click(screen.getByRole("menuitem", { name: "View" }));
  await waitFor(() =>
    expect(posted(sent, `${API}changelog/26.1.19`)).toHaveLength(1),
  );
});

test("the packages tab draws its frame before its rows", async () => {
  const info = structuredClone(firmwareAnswer("info_configured")) as Info;
  const base = info.package.find((row) => row.name === "base") as Package;
  info.package = Array.from({ length: 500 }, (_, at) => ({
    ...base,
    name: `package-${String(at)}`,
  }));
  serve(info);
  // What each commit drew: the search box (the frame) and the number of body rows.
  const commits: { frame: boolean; rows: number }[] = [];
  const record = () =>
    commits.push({
      frame: document.querySelector('input[placeholder="Name"]') !== null,
      rows: document.querySelectorAll("tbody tr").length,
    });
  render(
    <Profiler id="firmware" onRender={record}>
      <CoreFirmware tab="status" />
    </Profiler>,
  );
  await screen.findByText("opnsense");
  commits.length = 0;
  await userEvent.click(screen.getByRole("tab", { name: "Packages" }));
  // The first commit with the tab's frame has none of its rows yet.
  expect(commits.find(({ frame }) => frame)).toEqual({ frame: true, rows: 0 });
  // The header row and the 500 packages follow.
  expect(await screen.findAllByRole("row")).toHaveLength(501);
});

test("a refreshed package list draws its new state at once", async () => {
  const before = firmwareAnswer("info_configured") as Info;
  const after = structuredClone(before);
  for (const row of after.package) if (row.name === "base") row.locked = "1";
  const control = new Controller(() => undefined);
  // The base row's lock command as each commit drew it.
  const commits: (string | undefined)[] = [];
  const record = () => {
    const cell = screen.queryByText("base", { selector: "td" });
    commits.push(
      cell
        ?.closest("tr")
        ?.querySelector("[aria-label=Lock], [aria-label=Unlock]")
        ?.getAttribute("aria-label") ?? undefined,
    );
  };
  const tab = (info: Info) => (
    <Profiler id="packages" onRender={record}>
      <PackagesTab
        info={info}
        kept={false}
        control={control}
        search=""
        onSearch={() => undefined}
      />
    </Profiler>
  );
  const { rerender } = render(tab(before));
  await screen.findByText("base", { selector: "td" });
  commits.length = 0;
  rerender(tab(after));
  // The first commit after the refresh: a second click must not lock it again.
  expect(commits[0]).toBe("Unlock");
});

test("the package search keeps the matching rows, as rows and as cards", async () => {
  serve();
  const desktop = render(<CoreFirmware tab="packages" />);
  await within(panel()).findByText("base");
  await userEvent.type(within(panel()).getByPlaceholderText("Name"), "php85-c");
  await waitFor(() =>
    expect(
      within(panel())
        .getAllByRole("row")
        .slice(1)
        .map((row) => row.querySelector("td")?.textContent),
    ).toEqual(["php85-ctype", "php85-curl"]),
  );
  desktop.unmount();

  phone();
  serve();
  render(<CoreFirmware tab="packages" />);
  await within(panel()).findByText("base");
  await userEvent.type(within(panel()).getByPlaceholderText("Name"), "php85-c");
  await waitFor(() => expect(cards()).toHaveLength(2));
  expect(cardOf("php85-ctype")).toBeVisible();
  expect(cardOf("php85-curl")).toBeVisible();
});

test("a plugin search matching no plugin keeps the community link", async () => {
  serve();
  render(<CoreFirmware tab="plugins" />);
  await within(panel()).findByText("os-acme-client (missing)");
  await userEvent.type(within(panel()).getByPlaceholderText("Name"), "Click");
  await waitFor(() =>
    expect(within(panel()).queryByText("os-acme-client (missing)")).toBeNull(),
  );
  expect(
    within(panel()).getByRole("link", {
      name: "Click to view the community plugins.",
    }),
  ).toBeVisible();
});

/** A visit to `tab` answered as recorded, then left: the info answer is kept. Then the
 * page served as recorded again, but info's answer waits until the test gives it. */
async function revisit(tab: string, shown: string) {
  serve();
  const first = render(<CoreFirmware tab={tab} />);
  await within(panel()).findByText(shown);
  first.unmount();
  serve();
  const served = globalThis.fetch;
  const held: (() => void)[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string, init?: RequestInit) =>
      url.replace(/[?].*$/, "") === `${API}info`
        ? new Promise<Response>((reply) =>
            held.push(() => reply(served(url, init))),
          )
        : served(url, init),
    ),
  );
  render(<CoreFirmware tab={tab} />);
  return {
    answer() {
      held.shift()?.();
    },
  };
}

const rowOf = (name: string) => {
  const row = within(panel()).getByText(name).closest("tr");
  if (!row) throw new Error(`no row for ${name}`);
  return within(row);
};

const updating = () => screen.queryByRole("progressbar", { name: "Updating" });

test("kept packages show at once, their commands waiting for the fresh list", async () => {
  const page = await revisit("packages", "base");
  await within(panel()).findByText("base");
  expect(updating()).toBeInTheDocument();
  for (const name of ["Lock", "Reinstall"])
    expect(rowOf("base").getByRole("button", { name })).toBeDisabled();
  // A license is the package's own text: it acts on nothing.
  expect(rowOf("base").getByRole("button", { name: "License" })).toBeEnabled();
  page.answer();
  await waitFor(() => expect(updating()).toBeNull());
  for (const name of ["Lock", "Reinstall"])
    expect(rowOf("base").getByRole("button", { name })).toBeEnabled();
});

test("kept plugins show at once, Install and Remove waiting for the fresh list", async () => {
  const page = await revisit("plugins", "os-acme-client (missing)");
  expect(within(panel()).getByText("os-acme-client (missing)")).toBeVisible();
  expect(updating()).toBeInTheDocument();
  expect(
    rowOf("os-acme-client (missing)").getByRole("button", { name: "Install" }),
  ).toBeDisabled();
  expect(
    rowOf("os-theme-rebellion (misconfigured)").getByRole("button", {
      name: "Remove",
    }),
  ).toBeDisabled();
  page.answer();
  await waitFor(() => expect(updating()).toBeNull());
  expect(
    rowOf("os-acme-client (missing)").getByRole("button", { name: "Install" }),
  ).toBeEnabled();
  expect(
    rowOf("os-theme-rebellion (misconfigured)").getByRole("button", {
      name: "Remove",
    }),
  ).toBeEnabled();
});

test("kept rows' commands wait on a phone too", async () => {
  phone();
  const page = await revisit("packages", "base");
  await within(panel()).findByText("base");
  await userEvent.click(
    within(cardOf("base")).getByRole("button", { name: "Actions" }),
  );
  const menu = await screen.findByRole("menu");
  expect(within(menu).getByRole("menuitem", { name: "Lock" })).toHaveAttribute(
    "aria-disabled",
    "true",
  );
  await userEvent.keyboard("{Escape}");
  page.answer();
  await waitFor(() => expect(updating()).toBeNull());
});

test("the status tab shows the kept product at once", async () => {
  const page = await revisit("status", "opnsense");
  expect(within(panel()).getByText("opnsense")).toBeVisible();
  expect(updating()).toBeInTheDocument();
  // What the kept product offers (its audits, its conflicts) waits for the fresh one.
  expect(
    within(panel()).getByRole("button", { name: "Run an audit" }),
  ).toBeDisabled();
  page.answer();
  await waitFor(() => expect(updating()).toBeNull());
  expect(
    within(panel()).getByRole("button", { name: "Run an audit" }),
  ).toBeEnabled();
});

test("an action forgets the kept list", async () => {
  serve();
  const first = render(<CoreFirmware tab="packages" />);
  await within(panel()).findByText("base");
  await userEvent.click(rowOf("base").getByRole("button", { name: "Lock" }));
  first.unmount();
  serve();
  render(<CoreFirmware tab="packages" />);
  // Nothing kept: no rows until the fresh answer, and no marker.
  expect(updating()).toBeNull();
  expect(within(panel()).queryByText("base")).toBeNull();
});

test("an update's versions are labelled on a phone's card", async () => {
  phone();
  serve();
  render(<CoreFirmware tab="status" />);
  await screen.findByText("opnsense");
  await userEvent.click(
    screen.getByRole("button", { name: "Check for updates" }),
  );
  await waitFor(() => expect(cards().length).toBeGreaterThan(0));
  const card = cardOf("curl");
  expect(card.textContent).toContain("Current version: ");
  expect(card.textContent).toContain("New version: ");
});
