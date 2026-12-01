import { render, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { IpsecVti } from "./vti";

const API = "/api/ipsec/vti/";
const FORM = "/ferrowall/forms/OPNsense/IPsec/dialogVTI";

/** The recorded search, a legacy tunnel's VTI (keyed `ipsec<reqid>`) added to it. */
function search() {
  const answer = JSON.parse(recording("ipsec_vti_search").body) as {
    rows: Record<string, unknown>[];
  };
  // The recording's uuids are masked; the lab's VTI has its own.
  answer.rows = answer.rows.map((row) => ({
    ...row,
    uuid: "a66b194b-08bd-41cb-b494-c0a585e785b1",
  }));
  answer.rows.push({
    ...answer.rows[0],
    uuid: "ipsec13",
    reqid: "13",
    origin: "legacy",
    description: "legacy route",
  });
  return JSON.stringify(answer);
}

test("a legacy tunnel's VTI has no commands", async () => {
  stubFetch(({ url }) => {
    const path = url.replace(/\/$/, "");
    const ok = (body: string) => new Response(body, { status: 200 });
    if (path === FORM)
      return ok(JSON.stringify(recordedForm("OPNsense/IPsec/dialogVTI")));
    if (path === `${FORM}/grid/dialogVTI`)
      return ok(
        JSON.stringify(recordedForm("OPNsense/IPsec/dialogVTI", "grid")),
      );
    if (path === `${API}search`) return ok(search());
    if (path === "/api/ipsec/service/status")
      return ok(recording("ipsec_service_status").body);
    return new Response("", { status: 404 });
  });
  render(<IpsecVti />);
  const own = (await screen.findByText("lab_vti")).closest("tr");
  const legacy = screen.getByText("legacy route").closest("tr");
  if (!own || !legacy) throw new Error("no rows");
  expect(within(own).getByRole("button", { name: "Edit" })).toBeVisible();
  expect(within(own).getByRole("button", { name: "Delete" })).toBeVisible();
  expect(within(legacy).queryByRole("button", { name: "Edit" })).toBeNull();
  expect(within(legacy).queryByRole("button", { name: "Delete" })).toBeNull();
});
