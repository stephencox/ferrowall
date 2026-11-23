import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { IpsecKeyPairs } from "./key_pairs";

const API = "/api/ipsec/key_pairs/";
const FORM = "/ferrowall/forms/OPNsense/IPsec/dialogKeyPair";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`ipsec_keypairs_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === FORM)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/IPsec/dialogKeyPair")),
        { status: 200 },
      );
    if (path === `${FORM}/grid/dialogKeyPair`)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/IPsec/dialogKeyPair", "grid")),
        { status: 200 },
      );
    if (path === `${API}search_item` && method === "POST") return ok("search");
    if (path === `${API}get_item`) return ok("get_new");
    if (path === `${API}gen_key_pair/rsa/1024`) return ok("gen_rsa_1024");
    if (path === `${API}gen_key_pair/ecdsa/256`) return ok("gen_ecdsa_256");
    return new Response("", { status: 404 });
  });
}

test("a key pair is generated into the dialog", async () => {
  const sent = serve();
  render(<IpsecKeyPairs />);
  expect(await screen.findByText("lab_rsa")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  const size = await within(dialog).findByLabelText("Key size");
  // A new pair is RSA: its sizes, 2048 first chosen.
  expect(size).toHaveValue("2048");
  await userEvent.selectOptions(size, "1024");
  await userEvent.click(
    within(dialog).getByRole("button", { name: "Generate new." }),
  );
  await waitFor(() =>
    expect(within(dialog).getByLabelText("Public Key")).toHaveValue(
      "<public key>",
    ),
  );
  expect(within(dialog).getByLabelText("Private Key")).toHaveValue(
    "<private key>",
  );
  // ECDSA offers its curves, P-384 chosen.
  await userEvent.selectOptions(
    within(dialog).getByLabelText("Key Type"),
    "ECDSA",
  );
  expect(size).toHaveValue("384");
  await userEvent.selectOptions(size, "NIST P-256");
  await userEvent.click(
    within(dialog).getByRole("button", { name: "Generate new." }),
  );
  await waitFor(() =>
    expect(
      sent.filter((request) => request.url.includes("gen_key_pair/ecdsa/256")),
    ).toHaveLength(1),
  );
});
