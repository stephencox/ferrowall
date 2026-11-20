import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { CoreInitialSetup } from "./initial_setup";

const API = "/api/core/initial_setup/";
const FORMS = [
  "wizard_general_info",
  "wizard_network_wan",
  "wizard_network_lan",
  "wizard_deployment_type",
  "wizard_root_password",
];

function serve(setAnswers: unknown[]) {
  const queue = [...setAnswers];
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    for (const form of FORMS)
      if (url === `/ferrowall/forms/OPNsense/Core/${form}`)
        return ok(JSON.stringify(recordedForm(`OPNsense/Core/${form}`)));
    if (url === `${API}get`) return ok(recording("initial_setup_get").body);
    if (url === `${API}set` && method === "POST")
      return ok(JSON.stringify(queue.shift() ?? { result: "saved" }));
    if (url === `${API}configure` && method === "POST")
      return ok(JSON.stringify({ status: "done" }));
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.url === url && request.method === "POST")
    .map(
      ({ body }) =>
        JSON.parse(body ?? "{}") as { wizard: Record<string, unknown> },
    );

test("the wizard steps through and applies", async () => {
  const assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, assign });
  const sent = serve([
    // Welcome: its Next saves too.
    { result: "saved" },
    // General Information: a message on this tab keeps it.
    {
      result: "failed",
      validations: {
        "wizard.hostname": "[bad host] is not a valid IP address or hostname.",
      },
    },
    { result: "saved" },
    // WAN: a message for a later tab doesn't hold this one.
    {
      result: "failed",
      validations: { "wizard.password": "The passwords do not match." },
    },
  ]);
  render(<CoreInitialSetup />);
  expect(await screen.findByText(/This wizard will guide you/)).toBeVisible();
  expect(screen.queryByRole("tab", { name: "Network [WAN]" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Next" }));
  const hostname = await screen.findByLabelText("Hostname");
  expect(hostname).toHaveValue("labgate");
  await userEvent.clear(hostname);
  await userEvent.type(hostname, "bad host");
  await userEvent.click(screen.getByRole("button", { name: "Next" }));
  expect(
    await screen.findByText(/is not a valid IP address or hostname/),
  ).toBeVisible();
  await userEvent.clear(hostname);
  await userEvent.type(hostname, "wizgate");
  await userEvent.click(screen.getByRole("button", { name: "Next" }));
  // WAN: the static type's rows only.
  expect(
    await screen.findByRole("tab", { name: "Network [WAN]" }),
  ).toBeVisible();
  expect(screen.getByLabelText("IP Address")).toBeVisible();
  expect(screen.queryByLabelText("DHCP hostname")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Next" }));
  expect(
    await screen.findByRole("tab", { name: "Network [LAN]" }),
  ).toBeVisible();
  for (let step = 0; step < 3; step++)
    await userEvent.click(await screen.findByRole("button", { name: "Next" }));
  expect(await screen.findByText(/click apply to reconfigure/)).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(assign).toHaveBeenCalledWith("/index.php?wizard_done"),
  );
  const configured = posted(sent, `${API}configure`)[0];
  expect(configured?.wizard.hostname).toBe("wizgate");
  expect(posted(sent, `${API}set`)[1]?.wizard.hostname).toBe("bad host");
  vi.unstubAllGlobals();
});
