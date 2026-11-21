import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { FirewallCategory } from "./category";
import { FirewallGroup } from "./group";

/** The stock answers of `<prefix>_<case>` for each endpoint of `api`, and form `form`. */
function serve(api: string, form: string, prefix: string) {
  const FORM = `/ferrowall/forms/OPNsense/Firewall/${form}`;
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`${prefix}_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === FORM)
      return new Response(
        JSON.stringify(recordedForm(`OPNsense/Firewall/${form}`)),
        { status: 200 },
      );
    if (path === `${FORM}/grid/${form}`)
      return new Response(
        JSON.stringify(recordedForm(`OPNsense/Firewall/${form}`, "grid")),
        { status: 200 },
      );
    if (path === `${api}search_item` && method === "POST") return ok("search");
    if (path === `${api}get_item`) return ok("get_new");
    if (path === `${api}add_item` && method === "POST") return ok("add");
    if (path === `${api}upload` && method === "POST") return ok("upload_bad");
    if (path === `${api}reconfigure` && method === "POST")
      return ok("reconfigure");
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

test("the category page lists, adds and imports", async () => {
  const API = "/api/firewall/category/";
  const sent = serve(API, "categoryEdit", "firewall_category");
  render(<FirewallCategory />);
  const row = (await screen.findByText("lab_cat")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByTitle("ff8800")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(within(dialog).getByLabelText("Name"), "rec_cat");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, `${API}add_item`)).toHaveLength(1));
  expect(posted(sent, `${API}add_item`)[0]).toMatchObject({
    category: { name: "rec_cat" },
  });
  expect(screen.getByRole("link", { name: "Export as csv" })).toHaveAttribute(
    "href",
    `${API}download`,
  );
  // The CSV import lists what it refused.
  await userEvent.click(screen.getByRole("button", { name: "Import csv" }));
  const upload = await screen.findByRole("dialog", { name: "Import csv" });
  const file = new File(["name;color\nup_bad;zz\n"], "categories.csv", {
    type: "text/csv",
  });
  await userEvent.upload(within(upload).getByLabelText("File"), file);
  await userEvent.click(within(upload).getByRole("button", { name: "Import" }));
  expect(
    await within(upload).findByText(
      "1: color: A valid color code consists of 6 hex digits.",
    ),
  ).toBeVisible();
  expect(posted(sent, `${API}upload`)[0]).toEqual({
    payload: "name;color\nup_bad;zz\n",
  });
});

test("the group page links each group to its rules, and applies", async () => {
  const API = "/api/firewall/group/";
  const sent = serve(API, "groupEdit", "firewall_group");
  render(<FirewallGroup />);
  const lab = await screen.findByRole("link", { name: "lab_group" });
  expect(lab).toHaveAttribute(
    "href",
    "/ui/firewall/filter/#interface=lab_group",
  );
  // The system's own groups can't be edited.
  const enc = screen.getByRole("link", { name: "enc0" }).closest("tr");
  if (!enc) throw new Error("no row");
  expect(within(enc).queryByRole("button", { name: "Edit" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}reconfigure`)).toHaveLength(1),
  );
});

test("a category in use is refused with PHP's words", async () => {
  const API = "/api/firewall/category/";
  const UUID = "00000000-0000-4000-8000-000000000001";
  stubFetch(({ url, method }) => {
    const path = url.replace(/\/$/, "");
    const FORM = "/ferrowall/forms/OPNsense/Firewall/categoryEdit";
    if (path === FORM)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Firewall/categoryEdit")),
        { status: 200 },
      );
    if (path === `${FORM}/grid/categoryEdit`)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Firewall/categoryEdit", "grid")),
        { status: 200 },
      );
    if (path === `${API}search_item` && method === "POST")
      return new Response(
        recording("firewall_category_search").body.replace("<uuid>", UUID),
        { status: 200 },
      );
    if (path === `${API}del_item/${UUID}` && method === "POST")
      return new Response(recording("firewall_category_del_in_use").body, {
        status: 500,
      });
    return new Response("", { status: 404 });
  });
  render(<FirewallCategory />);
  const row = (await screen.findByText("lab_cat")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  await userEvent.click(
    within(await screen.findByRole("dialog")).getByRole("button", {
      name: "Delete",
    }),
  );
  expect(await screen.findByText(/^Category in use/)).toBeVisible();
});
