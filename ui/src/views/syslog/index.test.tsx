import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { SyslogIndex } from "./index";

const UUID = "00000000-0000-4000-8000-000000000001";

function serve(status = recording("syslog_status").body) {
  return stubFetch(({ url }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    switch (url) {
      case "/ferrowall/forms/OPNsense/Syslog/local":
        return ok(JSON.stringify(recordedForm("OPNsense/Syslog/local")));
      case "/ferrowall/forms/OPNsense/Syslog/dialogDestination":
        return ok(
          JSON.stringify(recordedForm("OPNsense/Syslog/dialogDestination")),
        );
      case "/ferrowall/forms/OPNsense/Syslog/dialogDestination/grid/dialogDestination":
        return ok(
          JSON.stringify(
            recordedForm("OPNsense/Syslog/dialogDestination", "grid"),
          ),
        );
      case "/api/syslog/settings/get":
        return ok(recording("syslog_get").body);
      case "/api/syslog/settings/set":
        return ok('{"result":"saved"}');
      case "/api/syslog/settings/search_destinations":
        return ok(
          recording("syslog_search_destinations_one").body.replace(
            "<uuid>",
            UUID,
          ),
        );
      case `/api/syslog/settings/get_destination/${UUID}`:
        return ok(recording("syslog_get_destination").body);
      case "/api/syslog/service/stats/":
        return ok(recording("syslog_stats").body);
      case "/api/syslog/service/status":
        return ok(status);
      case "/api/syslog/service/reconfigure":
      case "/api/syslog/service/reset":
        return ok('{"status":"ok"}');
      default:
        return new Response("", { status: 404 });
    }
  });
}

/** What was posted, leaving out the service widget's status calls. */
const posted = (sent: { url: string; method: string }[]) =>
  sent
    .filter(({ method }) => method === "POST")
    .map(({ url }) => url)
    .filter((url) => url !== "/api/syslog/service/status");

test("the logging page shows its tabs and saves", async () => {
  const sent = serve();
  render(<SyslogIndex tab="" />);
  for (const name of ["Local", "Remote", "Statistics"])
    expect(await screen.findByRole("tab", { name })).toBeVisible();
  expect(await screen.findByLabelText("Enable local logging")).toBeChecked();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  // Apply saves the local form first, then reconfigures.
  await waitFor(() =>
    expect(
      posted(sent).filter((url) => /settings\/set$|reconfigure$/.test(url)),
    ).toEqual(["/api/syslog/settings/set", "/api/syslog/service/reconfigure"]),
  );
});

test("the remote tab lists the destinations", async () => {
  serve();
  render(<SyslogIndex tab="" />);
  await userEvent.click(await screen.findByRole("tab", { name: "Remote" }));
  expect(await screen.findByText("192.0.2.10")).toBeVisible();
  expect(screen.getByRole("button", { name: "Apply" })).toBeVisible();
});

test("a destination's certificate shows only for TLS", async () => {
  serve();
  render(<SyslogIndex tab="" />);
  await userEvent.click(await screen.findByRole("tab", { name: "Remote" }));
  await screen.findByText("192.0.2.10");
  await userEvent.click(screen.getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog", {
    name: "Edit destination",
  });
  const transport = await within(dialog).findByLabelText("Transport");
  expect(within(dialog).queryByLabelText("Certificate")).toBeNull();
  await userEvent.selectOptions(transport, "tls4");
  expect(within(dialog).getByLabelText("Certificate")).toBeVisible();
});

test("the statistics are fetched at load and again when their tab is shown", async () => {
  const sent = serve();
  render(<SyslogIndex tab="" />);
  const stats = () =>
    posted(sent).filter((url) => url === "/api/syslog/service/stats/").length;
  await waitFor(() => expect(stats()).toBe(1));
  await userEvent.click(await screen.findByRole("tab", { name: "Statistics" }));
  await waitFor(() => expect(stats()).toBe(2));
});

test("the statistics tab searches the counters and has no apply", async () => {
  const sent = serve();
  render(<SyslogIndex tab="" />);
  await userEvent.click(await screen.findByRole("tab", { name: "Statistics" }));
  expect(await screen.findByText("d_local_ntpd")).toBeVisible();
  expect(
    screen.getByRole("columnheader", { name: "SourceInstance" }),
  ).toBeVisible();
  expect(posted(sent)).toContain("/api/syslog/service/stats/");
  expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
});

test("resetting the log files asks first", async () => {
  const sent = serve();
  render(<SyslogIndex tab="" />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Reset Log Files" }),
  );
  const ask = await screen.findByRole("dialog", { name: "Syslog" });
  expect(ask).toHaveTextContent(
    "Do you really want to reset the log files? This will erase all local log data.",
  );
  await userEvent.click(within(ask).getByRole("button", { name: "No" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(posted(sent)).not.toContain("/api/syslog/service/reset");
  await userEvent.click(
    screen.getByRole("button", { name: "Reset Log Files" }),
  );
  await userEvent.click(
    within(await screen.findByRole("dialog", { name: "Syslog" })).getByRole(
      "button",
      { name: "Yes" },
    ),
  );
  await waitFor(() =>
    expect(posted(sent)).toContain("/api/syslog/service/reset"),
  );
});

test("the service widget shows the state and its actions", async () => {
  serve();
  render(<SyslogIndex tab="" />);
  expect(await screen.findByRole("button", { name: "Restart" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Stop" })).toBeVisible();
  expect(screen.queryByRole("button", { name: "Start" })).toBeNull();
});

test("a stopped service offers start", async () => {
  serve(
    '{"status":"stopped","widget":{"caption_restart":"Restart","caption_start":"Start","caption_stop":"Stop"}}',
  );
  render(<SyslogIndex tab="" />);
  expect(await screen.findByRole("button", { name: "Start" })).toBeVisible();
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
});
