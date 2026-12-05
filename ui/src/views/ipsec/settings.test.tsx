import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { IpsecSettings } from "./settings";

const downloaded: string[] = [];
beforeEach(() => {
  downloaded.length = 0;
  vi.stubGlobal(
    "URL",
    Object.assign(URL, {
      createObjectURL: () => "blob:x",
      revokeObjectURL: () => undefined,
    }),
  );
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    downloaded.push(this.download);
  });
});
afterEach(() => vi.restoreAllMocks());

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === "/ferrowall/forms/OPNsense/IPsec/settings")
      return ok(JSON.stringify(recordedForm("OPNsense/IPsec/settings")));
    if (path === "/api/ipsec/settings/get")
      return ok(recording("ipsec_settings_get").body);
    if (path === "/api/ipsec/settings/set" && method === "POST")
      return ok('{"result":"saved"}');
    if (path === "/api/ipsec/service/reconfigure" && method === "POST")
      return ok('{"status":"ok"}');
    if (path === "/api/ipsec/service/status")
      return ok(recording("ipsec_service_status").body);
    if (path === "/api/ipsec/connections/swanctl")
      return ok('{"status":"success","content":"connections {\\n}\\n"}');
    return new Response("", { status: 404 });
  });
}

const sentTo = (sent: Sent[], path: string) =>
  sent.filter((request) => request.url.replace(/\/$/, "") === path);

test("the settings page saves and downloads swanctl.conf", async () => {
  const sent = serve();
  render(<IpsecSettings />);
  await userEvent.click(await screen.findByRole("tab", { name: "Charon" }));
  const threads = await screen.findByLabelText("Threads");
  expect(threads).toHaveValue("16");
  await userEvent.clear(threads);
  await userEvent.type(threads, "8");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(sentTo(sent, "/api/ipsec/service/reconfigure")).toHaveLength(1),
  );
  const saves = sentTo(sent, "/api/ipsec/settings/set");
  expect(saves).toHaveLength(1);
  expect(
    (JSON.parse(saves[0]?.body ?? "{}") as { ipsec: { charon: object } }).ipsec
      .charon,
  ).toMatchObject({ threads: "8" });
  expect(sent.indexOf(saves[0] as Sent)).toBeLessThan(
    sent.indexOf(sentTo(sent, "/api/ipsec/service/reconfigure")[0] as Sent),
  );
  // The swanctl.conf tab: no Apply there; a download after the stock page's warning.
  await userEvent.click(screen.getByRole("tab", { name: "swanctl.conf" }));
  expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Download" }));
  const warning = await screen.findByRole("dialog");
  expect(
    within(warning).getByText(
      "The file you are about to download may contain sensitive data. Please handle it with care.",
    ),
  ).toBeVisible();
  expect(sentTo(sent, "/api/ipsec/connections/swanctl")).toHaveLength(0);
  await userEvent.click(
    within(warning).getByRole("button", { name: "Download" }),
  );
  await waitFor(() => expect(downloaded).toHaveLength(1));
  expect(downloaded[0]).toMatch(/^swanctl\.conf_\d{8}-\d{6}\.txt$/);
  // Acknowledged once: the next download asks no more. Until the warning has unmounted the
  // page behind it is hidden, so the Download found is the closing dialog's, which can go
  // between finding it and the click (a lost click under load).
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await userEvent.click(screen.getByRole("button", { name: "Download" }));
  await waitFor(() => expect(downloaded).toHaveLength(2));
});
