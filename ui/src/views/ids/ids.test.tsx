import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test } from "vitest";
import { mediaStyle, phone } from "../../test/phone";
import { recording } from "../../test/recorded";
import { posted, serveRecorded } from "../../test/serve";
import { Ids } from "./index";
import { IdsPolicy } from "./policy";

const S = "/api/ids/settings/";
const V = "/api/ids/service/";

const RECORDED = {
  [`${S}get`]: "ids_settings_get",
  [`${S}check_policy_rule`]: "ids_settings_check_policy_rule",
  [`${S}list_rule_metadata`]: "ids_settings_rule_metadata",
  [`${S}searchinstalledrules`]: "ids_settings_rules_plain",
  [`${S}list_rulesets`]: "ids_settings_rulesets",
  [`${S}get_rulesetproperties`]: "ids_settings_ruleset_properties",
  [`${S}search_user_rule`]: "ids_settings_search_user_rule",
  [`${S}search_policy`]: "ids_settings_search_policy",
  [`${S}search_policy_rule`]: "ids_settings_search_policy_rule",
  [`${V}status`]: "ids_service_status",
  [`${V}get_alert_logs`]: "ids_service_alert_logs",
  [`${V}query_alerts`]: "ids_service_alerts",
  [`${S}get_rule_info/9000002`]: "ids_settings_rule_info",
};

const body = (request: { body?: string } | undefined) =>
  JSON.parse(request?.body ?? "{}") as Record<string, unknown>;

afterEach(() => {
  window.location.hash = "";
});

test("Settings' Apply saves the form, then reconfigures", async () => {
  const sent = serveRecorded(RECORDED, {
    [`${S}set`]: () => '{"result":"saved"}',
    [`${V}reconfigure`]: () => '{"status":"OK"}',
  });
  render(<Ids />);
  await userEvent.click(await screen.findByRole("button", { name: "Apply" }));
  await waitFor(() => expect(posted(sent, `${V}reconfigure`)).toHaveLength(1));
  const order = sent
    .filter(({ method }) => method === "POST")
    .map(({ url }) => url.replace(/\/$/, ""));
  expect(order.indexOf(`${S}set`)).toBeLessThan(
    order.indexOf(`${V}reconfigure`),
  );
  const general = (
    body(posted(sent, `${S}set`)[0]).ids as { general: Record<string, unknown> }
  ).general;
  expect(general.mode).toBe("pcap");
});

test("the rules filter posts each property's values joined, Drop posts the selection", async () => {
  window.location.hash = "#rules";
  const sent = serveRecorded(RECORDED, {
    [`${S}toggle_rule/9000001,9000002/drop`]: () => '{"result":"saved"}',
  });
  render(<Ids />);
  expect(await screen.findByText("LAB SSH probe")).toBeVisible();
  const filter = await screen.findByRole("listbox", { name: "Filters" });
  await waitFor(() =>
    expect(
      within(filter).getByRole("option", { name: "misc-activity" }),
    ).toBeTruthy(),
  );
  await userEvent.selectOptions(filter, ["misc-activity", "attempted-recon"]);
  await waitFor(() =>
    expect(
      posted(sent, `${S}searchinstalledrules`).some(
        (request) =>
          body(request).classtype === "attempted-recon,misc-activity",
      ),
    ).toBe(true),
  );
  for (const msg of ["LAB SSH probe", "LAB HTTP scan"]) {
    const row = screen.getByText(msg).closest("tr");
    if (!row) throw new Error("no row");
    await userEvent.click(
      within(row).getByRole("checkbox", { name: "Select" }),
    );
  }
  await userEvent.click(screen.getByRole("button", { name: "Drop" }));
  await waitFor(() =>
    expect(posted(sent, `${S}toggle_rule/9000001,9000002/drop`)).toHaveLength(
      1,
    ),
  );
});

test("an alert's info shows the alert and its rule, and its action posts set_rule", async () => {
  window.location.hash = "#alerts";
  const sent = serveRecorded(RECORDED, {
    [`${V}get_alert_info/1686`]: () =>
      JSON.stringify({
        timestamp: "2026-12-01T10:15:00.456789+0000",
        alert: "LAB DNS oddity",
        alert_sid: 9000002,
        src_ip: "198.51.100.13",
        filepos: 1686,
      }),
    [`${S}set_rule/9000002`]: () => '{"result":"saved"}',
  });
  render(<Ids />);
  const logs = await screen.findByRole("combobox", { name: "Alert log" });
  await waitFor(() =>
    expect(within(logs).getAllByRole("option").length).toBe(2),
  );
  await userEvent.selectOptions(
    logs,
    within(logs).getAllByRole("option")[1] as HTMLElement,
  );
  await waitFor(() =>
    expect(
      posted(sent, `${V}query_alerts`).some(
        (request) => body(request).fileid === "1",
      ),
    ).toBe(true),
  );
  await userEvent.selectOptions(
    logs,
    within(logs).getAllByRole("option")[0] as HTMLElement,
  );
  const info = (await screen.findAllByRole("button", { name: "View" }))[0];
  await userEvent.click(info as HTMLElement);
  const dialog = await screen.findByRole("dialog", { name: "Alert info" });
  expect(dialog).not.toHaveClass("MuiDialog-paperFullScreen");
  expect(within(dialog).getByText("198.51.100.13")).toBeVisible();
  // The Configured action row stacks like the rows above it.
  const action = within(dialog).getByText("Configured action").closest("tr");
  expect(mediaStyle(action, "(min-width:0px)")).toContain("display: block");
  expect(mediaStyle(action, "(min-width:900px)")).toContain(
    "display: table-row",
  );
  expect(
    mediaStyle(action?.querySelector("td") ?? null, "(min-width:0px)"),
  ).toContain("display: block");
  await userEvent.selectOptions(
    within(dialog).getByRole("combobox", { name: "Configured action" }),
    "drop",
  );
  await waitFor(() =>
    expect(posted(sent, `${S}set_rule/9000002`)).toHaveLength(1),
  );
  expect(body(posted(sent, `${S}set_rule/9000002`)[0])).toEqual({
    action: "drop",
    enabled: 1,
  });
});

test("on a phone an alert's info fills the screen", async () => {
  phone();
  window.location.hash = "#alerts";
  serveRecorded(RECORDED, {
    [`${V}get_alert_info/1686`]: () =>
      JSON.stringify({
        alert: "LAB DNS oddity",
        alert_sid: 9000002,
        src_ip: "198.51.100.13",
        filepos: 1686,
      }),
  });
  render(<Ids />);
  const info = (await screen.findAllByRole("button", { name: "View" }))[0];
  await userEvent.click(info as HTMLElement);
  const dialog = await screen.findByRole("dialog", { name: "Alert info" });
  expect(dialog).toHaveClass("MuiDialog-paperFullScreen");
  expect(within(dialog).getByText("198.51.100.13")).toBeVisible();
});

test("the Download tab updates rules and saves the ruleset properties", async () => {
  window.location.hash = "#download_settings";
  const sent = serveRecorded(RECORDED, {
    [`${V}update_rules`]: () => '{"status":"OK\\n\\n"}',
    [`${S}set_rulesetproperties`]: () => '{"result":"saved"}',
  });
  render(<Ids />);
  const token = await screen.findByRole("textbox", { name: "abuse_ch.token" });
  await userEvent.clear(token);
  await userEvent.type(token, "lab-token-2");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(posted(sent, `${S}set_rulesetproperties`)).toHaveLength(1),
  );
  expect(body(posted(sent, `${S}set_rulesetproperties`)[0])).toEqual({
    properties: { "abuse_ch.token": "lab-token-2" },
  });
  await userEvent.click(
    screen.getByRole("button", { name: "Download & Update Rules" }),
  );
  await waitFor(() => expect(posted(sent, `${V}update_rules`)).toHaveLength(1));
});

test("a policy's content is one multiple select per property, posted joined", async () => {
  const sent = serveRecorded(RECORDED, {
    [`${S}get_policy/*`]: () => recording("ids_settings_get_policy").body,
    [`${S}set_policy/*`]: () => '{"result":"saved"}',
  });
  render(<IdsPolicy />);
  const row = (await screen.findByText("lab drop alerts")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog");
  const severity = await within(dialog).findByRole("listbox", {
    name: "signature_severity",
  });
  expect(
    within(dialog).getByRole("listbox", { name: "classtype" }),
  ).toBeVisible();
  await userEvent.selectOptions(severity, [
    "signature_severity.Major",
    "signature_severity.Minor",
  ]);
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  const sets = () =>
    sent.filter(
      ({ url, method }) =>
        method === "POST" && url.startsWith(`${S}set_policy/`),
    );
  await waitFor(() => expect(sets()).toHaveLength(1));
  const policy = body(sets()[0]).policy as Record<string, unknown>;
  expect(policy.content).toBe(
    "signature_severity.Major,signature_severity.Minor",
  );
});
