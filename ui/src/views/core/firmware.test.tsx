import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  answer,
  firmwareAnswer,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { CoreFirmware } from "./firmware";

const API = "/api/core/firmware/";
const ok = (body: unknown) =>
  new Response(JSON.stringify(body), { status: 200 });

interface Serve {
  running?: string;
  /** upgradestatus's answers in turn, the last one repeated. */
  progress?: { status: string; log: string }[];
  status?: unknown;
  set?: unknown;
  /** info's answer, else the recorded one. */
  info?: unknown;
}

function serve(options: Serve = {}) {
  const progress = options.progress ?? [{ status: "done", log: "" }];
  let polled = 0;
  return stubFetch(({ url, method }) => {
    if (!url.startsWith(API)) return new Response("", { status: 404 });
    const action = url.slice(API.length).split("?")[0] ?? "";
    if (action === "info")
      return ok(options.info ?? firmwareAnswer("info_configured"));
    if (action === "running") return ok({ status: options.running ?? "ready" });
    if (action === "upgradestatus") {
      const found = progress[Math.min(polled, progress.length - 1)];
      polled += 1;
      return ok(found);
    }
    if (action === "get_options") return ok(firmwareAnswer("options"));
    if (action === "get") return answer("firmware_get");
    if (action === "status") return ok(options.status);
    if (action === "set" && method === "POST")
      return ok(options.set ?? { status: "ok" });
    if (method === "POST")
      return ok({
        status: "ok",
        msg_uuid: "0b2c3a14-0f00-4d00-8000-000000000001",
      });
    return new Response("", { status: 404 });
  });
}

const posts = (sent: Sent[]) =>
  sent.filter(({ method }) => method === "POST").map(({ url }) => url);

function row(name: string) {
  const cell = screen.getByText(name, { selector: "td, td *" });
  const found = cell.closest("tr");
  if (!found) throw new Error(`no row for ${name}`);
  return found;
}

test("each firmware tab loads its data", async () => {
  serve();
  const { unmount } = render(<CoreFirmware tab="status" />);
  expect(await screen.findByText("opnsense")).toBeVisible();
  expect(within(row("Version")).getByText("26.7")).toBeVisible();
  expect(within(row("Architecture")).getByText("amd64")).toBeVisible();
  expect(
    within(row("Checked on")).getByText("Thu Nov 19 08:37:45 UTC 2026"),
  ).toBeVisible();
  expect(
    screen.getByRole("button", { name: "Check for updates" }),
  ).toBeVisible();
  expect(screen.getByRole("button", { name: "Run an audit" })).toBeVisible();
  // A configured plugin is missing: the resolver is offered.
  expect(
    screen.getByRole("button", { name: "Resolve plugin conflicts" }),
  ).toBeVisible();
  unmount();

  const packages = render(<CoreFirmware tab="packages" />);
  expect(await screen.findByText("base")).toBeVisible();
  expect(within(row("base")).getByText("FreeBSD userland set")).toBeVisible();
  expect(
    within(row("base")).getByRole("button", { name: "Reinstall" }),
  ).toBeVisible();
  // Only what is installed.
  expect(screen.queryByText("os-acme-client")).toBeNull();
  packages.unmount();

  const plugins = render(<CoreFirmware tab="plugins" />);
  expect(await screen.findByText("os-missing (missing)")).toBeVisible();
  expect(screen.getByText("os-orphan (orphaned)")).toBeVisible();
  expect(screen.getByText("os-theme-rebellion (misconfigured)")).toBeVisible();
  // A community plugin shows once asked for.
  expect(screen.getByText("os-community")).not.toBeVisible();
  await userEvent.click(
    screen.getByRole("link", { name: "Click to view the community plugins." }),
  );
  expect(screen.getByText("os-community")).toBeVisible();
  plugins.unmount();

  // The box is 26.7.11 (the info's product_version); the installed release is marked.
  const info = structuredClone(firmwareAnswer("info_configured")) as {
    changelog: { version: string; date: string }[];
  };
  info.changelog.unshift({ version: "26.7.11", date: "2026-12-09" });
  serve({ info });
  const changelog = render(<CoreFirmware tab="changelog" />);
  expect(await screen.findByText("26.7.11 (installed)")).toBeVisible();
  expect(screen.getByText("26.7.1")).toBeVisible();
  expect(screen.getByText("2026-11-27")).toBeVisible();
  changelog.unmount();
  serve();

  const settings = render(<CoreFirmware tab="settings" />);
  const mirror = await screen.findByRole("combobox", { name: "Mirror" });
  await waitFor(() => expect(mirror).toHaveValue(""));
  const options = within(mirror)
    .getAllByRole("option")
    .map((option) => option.textContent);
  expect(options.slice(0, 3)).toEqual([
    "(default)",
    "(custom)",
    "Aalborg University (HTTPS, Aalborg, DK)",
  ]);
  expect(screen.getByRole("combobox", { name: "Type" })).toHaveValue("");
  settings.unmount();

  render(<CoreFirmware tab="updates" />);
  await waitFor(() =>
    expect(screen.getByRole("textbox", { name: "Output" })).toHaveValue(
      "No previous action log found.",
    ),
  );
});

test("the page follows an action already running", async () => {
  const sent = serve({
    running: "busy",
    progress: [
      { status: "running", log: "***GOT REQUEST TO AUDIT***\nworking" },
      { status: "running", log: "***GOT REQUEST TO AUDIT***\nworking" },
      { status: "done", log: "***GOT REQUEST TO AUDIT***\n***DONE***" },
    ],
  });
  render(<CoreFirmware tab="status" />);
  expect(await screen.findByRole("tab", { name: /Updates/ })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await waitFor(() =>
    expect(screen.getByRole("textbox", { name: "Output" })).toHaveValue(
      "***GOT REQUEST TO AUDIT***\n***DONE***",
    ),
  );
  // Done: the packages read again, and nothing was started.
  await waitFor(() =>
    expect(
      sent.filter(({ url }) => url === `${API}info`).length,
    ).toBeGreaterThan(1),
  );
  expect(posts(sent)).toEqual([]);
});

test("a check for updates shows what it found", async () => {
  const sent = serve({
    progress: [
      { status: "done", log: "" },
      {
        status: "done",
        log: "***GOT REQUEST TO CHECK FOR UPDATES***\n***DONE***",
      },
    ],
    status: firmwareAnswer("status_updates"),
  });
  render(<CoreFirmware tab="status" />);
  await screen.findByText("opnsense");
  await userEvent.click(
    screen.getByRole("button", { name: "Check for updates" }),
  );
  expect(
    await screen.findByText(
      "There are 6 updates available, total download size is 2.0GiB. This update requires a reboot.",
    ),
  ).toBeVisible();
  expect(within(row("curl")).getByText("downgrade")).toBeVisible();
  expect(within(row("os-acme")).getByText("new")).toBeVisible();
  // The target's changelog is opened, as the stock page opens it.
  expect(posts(sent)).toEqual([`${API}check`, `${API}changelog/26.7.1`]);
  // This update reboots: asked first.
  await userEvent.click(screen.getByRole("button", { name: "Update" }));
  expect(
    await screen.findByText(
      "The firewall will reboot directly after this firmware update.",
    ),
  ).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "OK" }));
  await waitFor(() =>
    expect(posts(sent)).toEqual([
      `${API}check`,
      `${API}changelog/26.7.1`,
      `${API}update`,
    ]),
  );
});

test("the target's changelog is asked for by its whole version", async () => {
  // 26.7.11: firmware.volt passes the target's new version untrimmed.
  const found = structuredClone(firmwareAnswer("status_updates")) as {
    all_packages: Record<string, { name: string; new: string }>;
  };
  for (const listing of Object.values(found.all_packages)) {
    if (listing.name === "opnsense") listing.new = "26.7.1_2";
  }
  const sent = serve({
    progress: [
      { status: "done", log: "" },
      {
        status: "done",
        log: "***GOT REQUEST TO CHECK FOR UPDATES***\n***DONE***",
      },
    ],
    status: found,
  });
  render(<CoreFirmware tab="status" />);
  await screen.findByText("opnsense");
  await userEvent.click(
    screen.getByRole("button", { name: "Check for updates" }),
  );
  await waitFor(() =>
    expect(posts(sent)).toEqual([`${API}check`, `${API}changelog/26.7.1_2`]),
  );
});

test("the product shows its fingerprint", async () => {
  // 26.7.11: the Commit row became Fingerprint (product_fingerprint).
  const info = structuredClone(firmwareAnswer("info_configured")) as {
    product: Record<string, unknown>;
  };
  info.product.product_fingerprint = "92892df20:185db0779";
  serve({ info });
  render(<CoreFirmware tab="status" />);
  await screen.findByText("opnsense");
  expect(
    within(row("Fingerprint")).getByText("92892df20:185db0779"),
  ).toBeVisible();
  expect(screen.queryByText("Commit")).toBeNull();
});

test("no updates says so", async () => {
  serve({
    progress: [{ status: "done", log: "x\n***DONE***" }],
    status: firmwareAnswer("status_none"),
  });
  render(<CoreFirmware tab="status" />);
  await screen.findByText("opnsense");
  await userEvent.click(
    screen.getByRole("button", { name: "Check for updates" }),
  );
  const dialog = await screen.findByRole("dialog", { name: "Firmware status" });
  expect(
    within(dialog).getByText(
      "There are no updates available on the selected mirror.",
    ),
  ).toBeVisible();
});

test("a reboot is waited out", async () => {
  serve({
    running: "busy",
    progress: [{ status: "reboot", log: "***REBOOT***" }],
  });
  render(<CoreFirmware tab="status" />);
  expect(
    await screen.findByRole("dialog", {
      name: "Performing reboot to finish this update",
    }),
  ).toBeVisible();
  expect(
    screen.getByText(
      "The system is being rebooted at the moment, please wait...",
    ),
  ).toBeVisible();
});

test("settings save what the stock form posts and show its messages", async () => {
  const sent = serve({
    set: {
      status: "failure",
      status_msg: ["A valid subscription is required for this firmware mirror"],
    },
  });
  render(<CoreFirmware tab="settings" />);
  const mirror = await screen.findByRole("combobox", { name: "Mirror" });
  await waitFor(() => expect(mirror).toHaveValue(""));
  await userEvent.selectOptions(mirror, "https://opnsense-update.deciso.com");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  const dialog = await screen.findByRole("dialog", { name: "Firmware status" });
  expect(
    within(dialog).getByText(
      "A valid subscription is required for this firmware mirror",
    ),
  ).toBeVisible();
  const body = sent.find(({ url }) => url === `${API}set`)?.body ?? "{}";
  expect(JSON.parse(body)).toEqual({
    firmware: {
      mirror: "https://opnsense-update.deciso.com",
      flavour: "",
      type: "",
      reboot: "0",
      aux: "0",
      subscription: "",
    },
  });
});
