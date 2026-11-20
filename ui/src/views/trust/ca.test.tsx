import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { TrustCa } from "./ca";

const API = "/api/trust/ca/";

/** The new item's answer with the lab root offered as an issuer. */
function getNew() {
  const body = JSON.parse(recording("trust_ca_get_new").body) as {
    ca: { caref: Record<string, unknown> };
  };
  body.ca.caref["6b1000000aaa1"] = { value: "Lab Root CA", selected: 0 };
  return JSON.stringify(body);
}

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === "/ferrowall/forms/OPNsense/Trust/dialogCa")
      return ok(JSON.stringify(recordedForm("OPNsense/Trust/dialogCa")));
    if (url === "/ferrowall/forms/OPNsense/Trust/dialogCa/grid/dialogCa")
      return ok(
        JSON.stringify(recordedForm("OPNsense/Trust/dialogCa", "grid")),
      );
    if (url === `${API}search/`) return ok(recording("trust_ca_search").body);
    if (url === `${API}get/`) return ok(getNew());
    if (url === `${API}ca_info/6b1000000aaa1`)
      return ok(recording("trust_ca_ca_info").body);
    if (url.startsWith(`${API}raw_dump/`))
      return ok(recording("trust_ca_raw_dump").body);
    if (url.startsWith(`${API}generate_file/`) && method === "POST")
      return ok(recording("trust_ca_generate_crt").body);
    if (url === `${API}add/` && method === "POST")
      return ok(
        JSON.stringify({
          result: "saved",
          uuid: "8d1a0b8e-0000-4000-8000-000000000001",
        }),
      );
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  JSON.parse(
    sent
      .filter((request) => request.url === url && request.method === "POST")
      .at(-1)?.body ?? "{}",
  ) as { ca?: Record<string, unknown> };

test("the authorities page creates and imports", async () => {
  const sent = serve();
  render(<TrustCa />);
  expect(await screen.findByText("Lab Intermediate CA")).toBeVisible();
  expect(screen.getByRole("tab", { name: "Certificates" })).toBeVisible();

  // A new internal CA: the issuer's subject fills the general fields.
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByLabelText("Key type")).toBeVisible();
  await userEvent.selectOptions(
    within(dialog).getByLabelText("Issuer"),
    "6b1000000aaa1",
  );
  await waitFor(() =>
    expect(within(dialog).getByLabelText("City")).toHaveValue("Middelharnis"),
  );
  expect(within(dialog).getByLabelText("Organization")).toHaveValue(
    "ferrowall lab",
  );

  // Importing: the key and general sections go, the certificate goes in.
  await userEvent.selectOptions(
    within(dialog).getByLabelText("Method"),
    "existing",
  );
  expect(within(dialog).queryByLabelText("Key type")).toBeNull();
  expect(within(dialog).queryByLabelText("City")).toBeNull();
  await userEvent.type(
    within(dialog).getByLabelText("Description"),
    "Imported",
  );
  await userEvent.type(
    within(dialog).getByLabelText("Certificate data"),
    "PEM",
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(posted(sent, `${API}add/`).ca?.action).toBe("existing"),
  );
  expect(posted(sent, `${API}add/`).ca).toMatchObject({
    descr: "Imported",
    crt_payload: "PEM",
  });
});

test("a row's certificate info and download", async () => {
  const sent = serve();
  render(<TrustCa />);
  // The root's own row (it is the external intermediate's issuer too).
  const row = (await screen.findAllByText("External Root"))
    .at(0)
    ?.closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(
    within(row).getByRole("button", { name: "show certificate info" }),
  );
  const info = await screen.findByRole("dialog", { name: "Certificate info" });
  expect(within(info).getByText(/Certificate:/)).toBeVisible();
  await userEvent.click(within(info).getByRole("button", { name: "Close" }));
  await userEvent.click(within(row).getByRole("button", { name: "Download" }));
  const download = await screen.findByRole("dialog", {
    name: "Certificate download",
  });
  expect(within(download).getByLabelText("File type")).toHaveValue("crt");
  await userEvent.click(
    within(download).getByRole("button", { name: "Download" }),
  );
  await waitFor(() =>
    expect(
      sent.some(
        (request) =>
          request.method === "POST" &&
          /\/api\/trust\/ca\/generate_file\/.+\/crt$/.test(request.url),
      ),
    ).toBe(true),
  );
});
