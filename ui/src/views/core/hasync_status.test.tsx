import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { haRecording, stubFetch } from "../../test/recorded";
import { CoreHasyncStatus } from "./hasync_status";

interface Service {
  name: string;
  status: boolean;
  id?: string;
}

/** The peer's services as the services search answers them, each with its uid. */
function services(stopped = "") {
  const peer = haRecording("peer-services") as {
    response: Record<string, Service>;
  };
  const rows = Object.values(peer.response).map((service) => ({
    ...service,
    uid: service.name,
    status: service.name === stopped ? false : service.status,
  }));
  return { rows, rowCount: rows.length, total: rows.length, current: 1 };
}

function serve(version: unknown = haRecording("peer-version"), stopped = "") {
  return stubFetch(({ url }) => {
    const ok = (body: unknown) =>
      new Response(JSON.stringify(body), { status: 200 });
    if (url === "/api/core/hasync_status/version") return ok(version);
    if (url === "/api/core/hasync_status/services/")
      return ok(services(stopped));
    if (url.startsWith("/api/core/hasync_status/"))
      return ok({ response: true, status: "ok" });
    return new Response("", { status: 404 });
  });
}

const rowOf = (text: string) => {
  const row = screen.getByText(text).closest("tr");
  if (!row) throw new Error(`no row for ${text}`);
  return within(row);
};

test("the status page shows the peer's services", async () => {
  serve(haRecording("peer-version"), "ntpd");
  render(<CoreHasyncStatus />);
  expect(await screen.findByText("Backup firewall versions")).toBeVisible();
  expect(screen.getAllByText("26.7")).toHaveLength(3);
  expect(await screen.findByText("Configd")).toBeVisible();
  // A running service restarts, and stops unless it has no check.
  const cron = rowOf("cron");
  expect(
    cron.getByRole("button", { name: "Synchronize and Restart" }),
  ).toBeVisible();
  expect(cron.getByRole("button", { name: "Stop" })).toBeVisible();
  const sysctl = rowOf("sysctl");
  expect(sysctl.queryByRole("button", { name: "Stop" })).toBeNull();
  // A stopped one starts.
  const ntpd = rowOf("ntpd");
  expect(ntpd.getByRole("button", { name: "Start" })).toBeVisible();
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(
    screen.queryByText(/Remote version differs from this machines/),
  ).toBeNull();
});

test("a service action is sent with its name and id, then the list again", async () => {
  const sent = serve();
  render(<CoreHasyncStatus />);
  await screen.findByText("Configd");
  const searches = () =>
    sent.filter(({ url }) => url === "/api/core/hasync_status/services/")
      .length;
  const before = searches();
  await userEvent.click(
    rowOf("cron").getByRole("button", { name: "Synchronize and Restart" }),
  );
  await waitFor(() =>
    expect(sent.map(({ method, url }) => `${method} ${url}`)).toContain(
      "POST /api/core/hasync_status/restart/cron/",
    ),
  );
  await waitFor(() => expect(searches()).toBe(before + 1));
});

test("all services restart together", async () => {
  const sent = serve();
  render(<CoreHasyncStatus />);
  await screen.findByText("Configd");
  expect(screen.getByText("Synchronize and reconfigure all")).toBeVisible();
  await userEvent.click(
    screen.getByRole("button", {
      name: "Synchronize and restart all services",
    }),
  );
  await waitFor(() =>
    expect(sent.map(({ method, url }) => `${method} ${url}`)).toContain(
      "POST /api/core/hasync_status/restart_all",
    ),
  );
});

test("a peer on another version is warned about", async () => {
  const version = haRecording("peer-version") as {
    response: { firmware: { version: string } };
  };
  serve({
    response: {
      ...version.response,
      firmware: { ...version.response.firmware, version: "26.1" },
    },
  });
  render(<CoreHasyncStatus />);
  expect(
    await screen.findByText(
      "Remote version differs from this machines, please update first before using any of the actions below to avoid breakage.",
    ),
  ).toBeVisible();
});

test("an unreachable peer is said to be", async () => {
  serve(haRecording("unreachable-version"));
  render(<CoreHasyncStatus />);
  expect(
    await screen.findByText(
      "The backup firewall is not accessible (check user credentials).",
    ),
  ).toBeVisible();
  expect(screen.queryByText("Loading....")).toBeNull();
});
