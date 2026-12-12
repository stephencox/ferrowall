import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { TrustCert } from "./cert";

const API = "/api/trust/cert/";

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
    if (url === "/ferrowall/forms/OPNsense/Trust/dialogCert")
      return ok(JSON.stringify(recordedForm("OPNsense/Trust/dialogCert")));
    if (url === "/ferrowall/forms/OPNsense/Trust/dialogCert/grid/dialogCert")
      return ok(
        JSON.stringify(recordedForm("OPNsense/Trust/dialogCert", "grid")),
      );
    if (url === `${API}search/` || url === `${API}search`)
      return ok(recording("trust_cert_search").body);
    if (url === `${API}get/`) return ok(recording("trust_cert_get_new").body);
    if (url === `${API}ca_list`)
      return ok(recording("trust_cert_ca_list").body);
    if (url === `${API}user_list`)
      return ok(recording("trust_cert_user_list").body);
    if (url.startsWith(`${API}generate_file/`) && method === "POST")
      return ok(
        JSON.stringify({
          status: "ok",
          descr: "Lab server",
          payload_b64: "UEtDUzEy",
        }),
      );
    if (url === `${API}add/` && method === "POST")
      return ok(
        JSON.stringify({
          result: "saved",
          uuid: "8d1a0b8e-0000-4000-8000-000000000002",
          private_key:
            "-----BEGIN PRIVATE KEY-----\nFAKE\n-----END PRIVATE KEY-----\n",
        }),
      );
    return new Response("", { status: 404 });
  });
}

const searches = (sent: Sent[]) =>
  sent
    .filter(
      (request) =>
        request.url.startsWith(`${API}search`) && request.method === "POST",
    )
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

test("the certificates page creates, signs and downloads", async () => {
  const sent = serve();
  render(<TrustCert />);
  expect(await screen.findByText("Lab server")).toBeVisible();

  // The authority filter narrows the search.
  await userEvent.selectOptions(
    await screen.findByLabelText("Authority"),
    "6b2000000aaa1",
  );
  await waitFor(() =>
    expect(searches(sent).at(-1)?.carefs).toEqual(["6b2000000aaa1"]),
  );

  // Signing a request: the request's rows show; the new key is downloaded after the add.
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  const method = within(dialog).getByLabelText("Method");
  const offered = within(method)
    .getAllByRole("option")
    .map((option) => (option as HTMLOptionElement).value);
  expect(offered.sort()).toEqual([
    "external",
    "import",
    "internal",
    "sign_csr",
  ]);
  await userEvent.selectOptions(method, "sign_csr");
  await userEvent.type(within(dialog).getByLabelText("Description"), "Signed");
  await userEvent.type(
    within(dialog).getByLabelText("Certificate signing request"),
    "CSR",
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(downloaded).toContain("key.pem"));
  const add = sent.filter((request) => request.url === `${API}add/`).at(-1);
  expect(JSON.parse(add?.body ?? "{}")).toMatchObject({
    cert: { action: "sign_csr", csr_payload: "CSR", descr: "Signed" },
  });

  // A PKCS #12 download, with its password.
  const row = (await screen.findByText("Lab server")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Download" }));
  const download = await screen.findByRole("dialog", {
    name: "Certificate download",
  });
  expect(within(download).getByLabelText("File type")).toHaveValue("pkcs12");
  await userEvent.type(
    within(download).getByLabelText("Password"),
    "lab-only-pass",
  );
  await userEvent.click(
    within(download).getByRole("button", { name: "Download" }),
  );
  await waitFor(() => expect(downloaded).toContain("Lab server_cert.p12"));
  const generated = sent
    .filter((request) => request.url.includes("/generate_file/"))
    .at(-1);
  expect(generated?.url).toMatch(/\/pkcs12$/);
  expect(JSON.parse(generated?.body ?? "{}")).toEqual({
    password: "lab-only-pass",
  });
});

test("the search sends its phrase, sort and page with the page's filters", async () => {
  const sent = serve();
  render(<TrustCert />);
  expect(await screen.findByText("Lab server")).toBeVisible();
  // As cert.volt's requestHandler: the stock request, the filters added to it.
  expect(searches(sent)[0]).toEqual({ current: 1, rowCount: 50, sort: {} });
  await userEvent.selectOptions(
    await screen.findByLabelText("Authority"),
    "6b2000000aaa1",
  );
  await userEvent.click(screen.getByRole("button", { name: "Description" }));
  await userEvent.type(screen.getByPlaceholderText("Search"), "Lab");
  await waitFor(() =>
    expect(searches(sent).at(-1)).toMatchObject({
      current: 1,
      rowCount: 50,
      sort: { descr: "asc" },
      searchPhrase: "Lab",
      carefs: ["6b2000000aaa1"],
    }),
  );
});
