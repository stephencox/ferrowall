import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { FirewallAliasUtil } from "./alias_util";

const API = "/api/firewall/alias_util/";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`firewall_alias_util_${name}`).body, {
        status: 200,
      });
    const path = url.replace(/\/$/, "");
    if (path === `${API}aliases`) return ok("aliases");
    if (path.startsWith(`${API}list/`) && method === "POST")
      return ok("list_hosts");
    if (path.startsWith(`${API}add/`) && method === "POST")
      return ok("add_host");
    if (path.startsWith(`${API}delete/`) && method === "POST")
      return ok("delete_host");
    if (path.startsWith(`${API}flush/`) && method === "POST")
      return ok("flush");
    if (path === `${API}find_references` && method === "POST")
      return ok("references");
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  sent
    .filter(
      (request) =>
        request.url.replace(/\/$/, "") === url && request.method === "POST",
    )
    .map((request) => JSON.parse(request.body ?? "{}") as unknown);

test("the alias tables page lists, adds, deletes and flushes", async () => {
  const sent = serve();
  render(<FirewallAliasUtil />);
  const table = await screen.findByLabelText("Table");
  await userEvent.selectOptions(table, "lab_hosts");
  const row = (await screen.findByText("192.0.2.11")).closest("tr");
  if (!row) throw new Error("no row");
  // Stock's row has Delete only: its grid has no get or set to edit with.
  expect(
    within(row)
      .getAllByRole("button")
      .map((button) => button.getAttribute("aria-label")),
  ).toEqual(["Delete"]);

  await userEvent.type(
    screen.getByPlaceholderText("Quick add address"),
    "192.0.2.99",
  );
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  await waitFor(() =>
    expect(posted(sent, `${API}add/lab_hosts`)).toEqual([
      { address: "192.0.2.99" },
    ]),
  );

  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  await waitFor(() =>
    expect(posted(sent, `${API}delete/lab_hosts`)).toEqual([
      { address: "192.0.2.11" },
    ]),
  );

  await userEvent.click(screen.getByRole("button", { name: "Flush" }));
  const ask = await screen.findByRole("dialog", { name: "Tables" });
  expect(
    within(ask).getByText("Do you really want to flush this table?"),
  ).toBeVisible();
  await userEvent.click(within(ask).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posted(sent, `${API}flush/lab_hosts`)).toHaveLength(1),
  );
});

test("finding an address's references opens the table picked", async () => {
  const sent = serve();
  render(<FirewallAliasUtil />);
  await screen.findByLabelText("Table");
  await userEvent.click(
    screen.getByRole("button", { name: "Find references" }),
  );
  const dialog = await screen.findByRole("dialog", { name: "Find references" });
  await userEvent.type(
    within(dialog).getByLabelText("IP address"),
    "192.0.2.10",
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Search" }));
  await userEvent.click(await within(dialog).findByText("lab_nets"));
  expect(posted(sent, `${API}find_references`)).toEqual([{ ip: "192.0.2.10" }]);
  await waitFor(() =>
    expect(screen.getByLabelText("Table")).toHaveValue("lab_nets"),
  );
});
