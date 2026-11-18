import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, stubFetch } from "../../test/recorded";
import { CoreSnapshots } from "./snapshot";

const DEFAULT = "e918b3ca-7846-3104-8c4d-feb016a9e618";
const UPGRADE = "03a051b2-ccc4-3941-bbbd-b34c744b0dee";
const rows = [
  {
    uuid: DEFAULT,
    name: "default",
    active: "NR",
    mountpoint: "/",
    size: "1.2G",
    created_str: "2026-11-10 09:15",
    created: 1794000000,
  },
  {
    uuid: UPGRADE,
    name: "before.upgrade",
    active: "-",
    mountpoint: "-",
    size: "12K",
    created_str: "2026-11-12 22:01",
    created: 1794000000,
  },
];

function serve(supported: boolean) {
  return stubFetch(({ url }) => {
    const ok = (body: unknown) =>
      new Response(JSON.stringify(body), { status: 200 });
    if (url === "/api/core/snapshots/is_supported/") return ok({ supported });
    if (url === "/ferrowall/forms/OPNsense/Core/snapshot")
      return ok(recordedForm("OPNsense/Core/snapshot"));
    if (url === "/ferrowall/forms/OPNsense/Core/snapshot/grid/snapshot")
      return ok(recordedForm("OPNsense/Core/snapshot", "grid"));
    if (url === "/api/core/snapshots/search")
      return ok({ rows, rowCount: 2, total: 2, current: 1 });
    if (url.startsWith("/api/core/snapshots/activate/"))
      return ok({
        status: "ok",
        result: "bootenvironment executed activate successfully",
      });
    return new Response("", { status: 404 });
  });
}

test("the page says when snapshots are unsupported", async () => {
  const sent = serve(false);
  render(<CoreSnapshots />);
  expect(
    await screen.findByText(
      /Snapshots are only available when a ZFS file system is used\./,
    ),
  ).toBeVisible();
  expect(
    screen.getByText(
      /please refer to our documentation or support resources\./,
    ),
  ).toBeVisible();
  expect(sent.map(({ url }) => url)).not.toContain(
    "/api/core/snapshots/search",
  );
});

test("a supported system lists its snapshots and activates one", async () => {
  const sent = serve(true);
  render(<CoreSnapshots />);
  expect(await screen.findByText("before.upgrade")).toBeVisible();
  // The state's meaning on hover; the time in the browser's zone.
  expect(
    screen.getByLabelText("Snapshot is active and will be used on reboots"),
  ).toHaveTextContent("NR");
  const created = new Date(1794000000 * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  const local = `${created.getFullYear()}-${pad(created.getMonth() + 1)}-${pad(created.getDate())} ${pad(created.getHours())}:${pad(created.getMinutes())}`;
  expect(screen.getAllByText(local)).toHaveLength(2);
  expect(screen.queryByRole("button", { name: "Delete selected" })).toBeNull();
  const row = screen.getByText("before.upgrade").closest("tr");
  if (!row) throw new Error("no row");
  const searches = () =>
    sent.filter(({ url }) => url === "/api/core/snapshots/search").length;
  const before = searches();
  await userEvent.click(within(row).getByRole("button", { name: "Activate" }));
  await waitFor(() =>
    expect(sent.map(({ method, url }) => `${method} ${url}`)).toContain(
      `POST /api/core/snapshots/activate/${UPGRADE}`,
    ),
  );
  await waitFor(() => expect(searches()).toBe(before + 1));
});
