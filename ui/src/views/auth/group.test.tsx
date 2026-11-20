import { render, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { AuthGroup } from "./group";
import { AuthPriv } from "./priv";

const ok = (body: unknown) =>
  new Response(JSON.stringify(body), { status: 200 });

function serve() {
  return stubFetch(({ url }) => {
    for (const form of ["dialogGroup", "dialogPriv"]) {
      if (url === `/ferrowall/forms/OPNsense/Auth/${form}`)
        return ok(recordedForm(`OPNsense/Auth/${form}`));
      if (url === `/ferrowall/forms/OPNsense/Auth/${form}/grid/${form}`)
        return ok(recordedForm(`OPNsense/Auth/${form}`, "grid"));
    }
    if (url === "/api/auth/group/search/")
      return new Response(recording("auth_group_search_after").body);
    if (url === "/api/auth/priv/search/")
      return new Response(recording("auth_priv_search").body);
    return new Response("", { status: 404 });
  });
}

const rowOf = (text: string) => {
  const row = screen.getByText(text).closest("tr");
  if (!row) throw new Error(`no row for ${text}`);
  return row;
};

test("the groups page lists each group's members by name and offers no clone", async () => {
  serve();
  render(<AuthGroup />);
  expect(await screen.findByText("ops")).toBeVisible();
  const ops = rowOf("ops");
  expect(within(ops).getByText("limited, readonly")).toBeVisible();
  expect(within(ops).getByRole("button", { name: "Edit" })).toBeVisible();
  expect(within(ops).queryByRole("button", { name: "Clone" })).toBeNull();
});

test("the privileges page lists each privilege's patterns and holders, edit only", async () => {
  serve();
  render(<AuthPriv />);
  expect(
    await screen.findByText("System: Configuration: Backups"),
  ).toBeVisible();
  const backups = rowOf("System: Configuration: Backups");
  expect(within(backups).getByRole("button", { name: "Edit" })).toBeVisible();
  expect(within(backups).queryByRole("button", { name: "Delete" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Add" })).toBeNull();
});
