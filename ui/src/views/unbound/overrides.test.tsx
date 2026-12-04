import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { UnboundOverrides, shownServer } from "./overrides";

let count = 0;
/** A recorded answer, its masked uuids made distinct again. */
const distinct = (body: string) =>
  body.replace(
    /<uuid>/g,
    () => `00000000-0000-4000-8000-${String(++count).padStart(12, "0")}`,
  );

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    const path = url.replace(/[?].*$/, "").replace(/\/$/, "");
    const grid = /^\/ferrowall\/forms\/(.+)\/grid\/.+$/.exec(path);
    if (grid?.[1]) return ok(JSON.stringify(recordedForm(grid[1], "grid")));
    const form = /^\/ferrowall\/forms\/(.+)$/.exec(path);
    if (form?.[1]) return ok(JSON.stringify(recordedForm(form[1])));
    if (path === "/api/unbound/settings/search_host_override")
      return ok(distinct(recording("unbound_settings_host_search").body));
    if (
      path.startsWith("/api/unbound/settings/toggle_host_alias") &&
      method === "POST"
    )
      return ok('{"result":"Disabled","changed":true}');
    if (path === "/api/unbound/service/status")
      return ok(recording("unbound_service_status").body);
    return new Response("", { status: 404 });
  });
}

test("the overrides grid shows alias-a under lab-a; its toggle calls toggle_host_alias", async () => {
  const sent = serve();
  render(<UnboundOverrides />);
  await screen.findByText("lab-mx");
  expect(screen.queryByText("alias-a")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Expand" }));
  const row = (await screen.findByText("alias-a")).closest("tr");
  if (!row) throw new Error("no alias row");
  await userEvent.click(within(row).getByRole("checkbox"));
  await waitFor(() =>
    expect(
      sent.some(
        ({ url, method }) =>
          method === "POST" &&
          url.startsWith("/api/unbound/settings/toggle_host_alias/"),
      ),
    ).toBe(true),
  );
});

test("a host opened before a reload of the page is closed again", async () => {
  serve();
  const { unmount } = render(<UnboundOverrides />);
  await screen.findByText("lab-mx");
  await userEvent.click(screen.getByRole("button", { name: "Expand" }));
  await screen.findByText("alias-a");
  unmount();
  render(<UnboundOverrides />);
  await screen.findByText("lab-mx");
  expect(screen.queryByText("alias-a")).toBeNull();
  expect(screen.getByRole("button", { name: "Expand" })).toBeVisible();
});

test("the Value column shows an MX host with its priority", () => {
  expect(
    shownServer({ mx: "lab-a.lab.internal", mxprio: "10", server: "" }),
  ).toBe("lab-a.lab.internal (prio 10)");
  expect(shownServer({ mx: "", mxprio: "", server: "192.0.2.10" })).toBe(
    "192.0.2.10",
  );
});
