import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test } from "vitest";
import { posted, serveRecorded } from "../../test/serve";
import { MonitSettings } from "./settings";
import { MonitStatus } from "./status";

const API = "/api/monit/settings/";

const RECORDED = {
  [`${API}get_general`]: "monit_settings_get_general",
  [`${API}search_alert`]: "monit_settings_search_alert",
  [`${API}search_service`]: "monit_settings_search_service",
  [`${API}search_test`]: "monit_settings_search_test",
  [`${API}get_service`]: "monit_settings_get_service_new",
  "/api/monit/service/status": "monit_service_status",
  "/api/monit/status/get/html": "monit_status_get_html",
};

afterEach(() => {
  window.location.hash = "";
});

test("Apply saves the General form, then reconfigures", async () => {
  const sent = serveRecorded(RECORDED, {
    [`${API}set`]: () => '{"result":"saved"}',
    "/api/monit/service/reconfigure": () => '{"status":"ok"}',
  });
  render(<MonitSettings />);
  // The polling interval, from get_general (the httpd user is behind "advanced").
  expect(await screen.findByDisplayValue("120")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, "/api/monit/service/reconfigure")).toHaveLength(1),
  );
  const order = sent
    .filter(({ method }) => method === "POST")
    .map(({ url }) => url.replace(/\/$/, ""));
  expect(order.indexOf(`${API}set`)).toBeLessThan(
    order.indexOf("/api/monit/service/reconfigure"),
  );
  const body = JSON.parse(posted(sent, `${API}set`)[0]?.body ?? "{}") as {
    monit: { general: Record<string, unknown> };
  };
  expect(body.monit.general.httpdUsername).toBe("lab");
});

test("a refused save is not reconfigured", async () => {
  const sent = serveRecorded(RECORDED, {
    [`${API}set`]: () =>
      '{"result":"failed","validations":{"monit.general.httpdPort":"Local Monit Port needs to be an integer value between 0 and 65535."}}',
    "/api/monit/service/reconfigure": () => '{"status":"ok"}',
  });
  render(<MonitSettings />);
  // The polling interval, from get_general (the httpd user is behind "advanced").
  expect(await screen.findByDisplayValue("120")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(
    await screen.findByText(
      "Local Monit Port needs to be an integer value between 0 and 65535.",
    ),
  ).toBeVisible();
  expect(posted(sent, "/api/monit/service/reconfigure")).toHaveLength(0);
});

test("the service dialog shows the rows its type uses", async () => {
  window.location.hash = "#services";
  serveRecorded(RECORDED);
  render(<MonitSettings />);
  expect(await screen.findByText("LabNet")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  const type = await within(dialog).findByRole("combobox", { name: "Type" });
  const rows = () =>
    [
      "PID File",
      "Match",
      "Path",
      "Program Timeout",
      "Address",
      "Interface",
      "Start",
      "Stop",
      "Depends",
    ].filter((label) => within(dialog).queryAllByText(label).length > 0);
  await userEvent.selectOptions(type, "process");
  expect(rows()).toEqual(["PID File", "Match", "Start", "Stop", "Depends"]);
  await userEvent.selectOptions(type, "host");
  expect(rows()).toEqual(["Address", "Start", "Stop", "Depends"]);
  await userEvent.selectOptions(type, "network");
  expect(rows()).toEqual(["Address", "Interface", "Start", "Stop", "Depends"]);
  await userEvent.selectOptions(type, "system");
  expect(rows()).toEqual([]);
  await userEvent.selectOptions(type, "file");
  // Program Timeout is an advanced field: it shows only with "advanced" on.
  expect(rows()).toEqual(["Path", "Start", "Stop", "Depends"]);
});

test("the status page shows Monit's text page in the message region", async () => {
  const sent = serveRecorded(RECORDED);
  render(<MonitStatus />);
  expect(await screen.findByText(/System 'labgate\.internal'/)).toBeVisible();
  expect(posted(sent, "/api/monit/status/get/html")).toHaveLength(1);
});
