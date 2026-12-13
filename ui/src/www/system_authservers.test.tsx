import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { cardsOf, grids, phone } from "../test/phone";
import { stubFetch, type Sent } from "../test/recorded";
import { SystemAuthservers } from "./system_authservers";

const PAGE = "/ferrowall/www/system_authservers.php";
const PICKER = "/ferrowall/www/system_usermanager_settings_ldapacpicker.php";

const empty = {
  sync_memberof_groups: [],
  sync_default_groups: [],
};

const page = {
  servers: [
    {
      id: 0,
      name: "Seed LDAP",
      type: "ldap",
      description: "LDAP",
      host: "ldap.example.test",
      pconfig: {
        ...empty,
        type: "ldap",
        name: "Seed LDAP",
        ldap_host: "ldap.example.test",
        ldap_port: "389",
        ldap_urltype: "TCP - Standard",
        ldap_protver: "3",
        ldap_scope: "one",
        ldap_basedn: "dc=example,dc=test",
        ldap_authcn: "ou=people,dc=example,dc=test",
        ldap_attr_user: "uid",
        ldap_binddn: "",
        ldap_bindpw: "",
        ldap_read_properties: true,
        sync_memberof: true,
        sync_memberof_groups: ["admins"],
      },
    },
    {
      id: 1,
      name: "Local Database",
      type: "local",
      description: "Local Database",
      host: "labgate",
      pconfig: { ...empty, type: "local", name: "Local Database" },
    },
  ],
  new: {
    ...empty,
    type: "ldap",
    ldap_protver: 3,
    radius_srvcs: "both",
    radius_auth_port: "1812",
    radius_acct_port: "1813",
    sync_memberof_constraint: true,
    otpLength: 6,
    radius_protocol: "PAP",
  },
  types: [
    { type: "ldap", description: "LDAP", fields: [] },
    {
      type: "totp",
      description: "Local + Timebased One Time Password",
      fields: [
        {
          name: "otpLength",
          label: "Token length",
          type: "dropdown",
          help: "Token length to use",
          default: 6,
          options: ["6", "8"],
        },
        {
          name: "passwordFirst",
          label: "Reverse token order",
          type: "checkbox",
          help: null,
          default: null,
          options: [],
        },
      ],
    },
    {
      type: "radius",
      description: "Radius",
      fields: [
        {
          name: "radius_protocol",
          label: "Protocol",
          type: "dropdown",
          help: null,
          default: "PAP",
          options: ["PAP", "MSCHAPv2"],
        },
      ],
    },
  ],
  groups: ["admins", "staff"],
};

function serve(data: unknown = page) {
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(JSON.stringify(data), { status: 200 });
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify({ result: "saved", savemsg: null }));
    if (url === PICKER && method === "POST")
      return new Response(
        JSON.stringify([
          { value: "ou=people,dc=lab,dc=internal", selected: false },
          { value: "ou=groups,dc=lab,dc=internal", selected: false },
        ]),
      );
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url = PAGE) =>
  JSON.parse(
    sent
      .filter((request) => request.url === url && request.method === "POST")
      .at(-1)?.body ?? "{}",
  ) as Record<string, unknown>;

beforeEach(() =>
  window.history.replaceState({}, "", "/system_authservers.php"),
);

test("the servers page lists each server, Local Database without a delete", async () => {
  serve();
  render(<SystemAuthservers />);
  const row = (await screen.findByText("Seed LDAP")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText("ldap.example.test")).toBeVisible();
  const local = screen.getAllByText("Local Database").at(0)?.closest("tr");
  if (!local) throw new Error("no local row");
  expect(within(local).getByText("labgate")).toBeVisible();
  expect(within(local).queryByRole("button", { name: "Delete" })).toBeNull();
  expect(screen.getByRole("link", { name: "Add" })).toHaveAttribute(
    "href",
    "/system_authservers.php?act=new",
  );
});

test("the servers page edits each type and posts only its fields", async () => {
  const sent = serve();
  window.history.replaceState({}, "", "/system_authservers.php?act=new");
  render(<SystemAuthservers />);
  expect(await screen.findByLabelText("Hostname or IP address")).toBeVisible();
  // Both empty group lists show the stock picker's placeholder.
  expect(screen.getAllByText("Nothing selected")).toHaveLength(2);
  await userEvent.selectOptions(screen.getByLabelText("Type"), "radius");
  expect(screen.queryByLabelText("Base DN")).toBeNull();
  await userEvent.type(
    screen.getByLabelText("Descriptive name"),
    "Corp RADIUS",
  );
  await userEvent.type(
    screen.getByLabelText("Hostname or IP address"),
    "192.0.2.10",
  );
  await userEvent.type(screen.getByLabelText("Shared Secret"), "labsecret");
  await userEvent.selectOptions(screen.getByLabelText("Protocol"), "MSCHAPv2");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent).type).toBe("radius"));
  const body = posted(sent);
  expect(body).toMatchObject({
    save: "Save",
    name: "Corp RADIUS",
    radius_host: "192.0.2.10",
    radius_secret: "labsecret",
    radius_srvcs: "both",
    radius_auth_port: "1812",
    radius_acct_port: "1813",
    radius_protocol: "MSCHAPv2",
  });
  expect(body).not.toHaveProperty("ldap_host");
  expect(body).not.toHaveProperty("id");
  // Saved: back to the list, as PHP's redirect.
  expect(await screen.findByText("Seed LDAP")).toBeVisible();
  expect(window.location.search).toBe("");
});

test("an unknown id opens an empty form that adds a server, as stock's edit with no server", async () => {
  const sent = serve();
  window.history.replaceState({}, "", "/system_authservers.php?act=edit&id=7");
  render(<SystemAuthservers />);
  // Stock fills nothing in: no "new" defaults, and the name and type can be chosen.
  expect(await screen.findByLabelText("Descriptive name")).toHaveValue("");
  expect(screen.getByLabelText("Type")).toHaveValue("ldap");
  await userEvent.selectOptions(screen.getByLabelText("Type"), "radius");
  expect(screen.getByLabelText("Authentication port value")).toHaveValue("");
  await userEvent.type(
    screen.getByLabelText("Descriptive name"),
    "Corp RADIUS",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent).name).toBe("Corp RADIUS"));
  expect(posted(sent)).not.toHaveProperty("id");
});

test.each(["?act=edit", "?act=edit&id=", "?act=edit&id=01", "?act=edit&id=2"])(
  "%s is the empty form, not a server",
  async (search) => {
    serve();
    window.history.replaceState({}, "", `/system_authservers.php${search}`);
    render(<SystemAuthservers />);
    expect(await screen.findByLabelText("Descriptive name")).toHaveValue("");
  },
);

test("a totp server shows its type's options", async () => {
  const sent = serve();
  window.history.replaceState({}, "", "/system_authservers.php?act=new");
  render(<SystemAuthservers />);
  await userEvent.selectOptions(await screen.findByLabelText("Type"), "totp");
  await userEvent.type(screen.getByLabelText("Descriptive name"), "Lab TOTP");
  expect(screen.getByLabelText("Token length")).toHaveValue("6");
  await userEvent.selectOptions(screen.getByLabelText("Token length"), "8");
  await userEvent.click(screen.getByLabelText("Reverse token order"));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent).otpLength).toBe("8"));
  expect(posted(sent)).toMatchObject({ type: "totp", passwordFirst: "1" });
});

test("editing keeps the server's id and the picker fills the containers", async () => {
  const sent = serve();
  window.history.replaceState({}, "", "/system_authservers.php?act=edit&id=0");
  render(<SystemAuthservers />);
  expect(await screen.findByLabelText("Base DN")).toHaveValue(
    "dc=example,dc=test",
  );
  expect(screen.queryByLabelText("Type")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Select" }));
  const dialog = await screen.findByRole("dialog");
  await waitFor(() =>
    expect(posted(sent, PICKER)).toMatchObject({
      host: "ldap.example.test",
      port: "389",
      basedn: "dc=example,dc=test",
      authcn: "ou=people,dc=example,dc=test",
      urltype: "TCP - Standard",
    }),
  );
  await userEvent.click(
    within(dialog).getByLabelText("ou=groups,dc=lab,dc=internal"),
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  expect(screen.getByLabelText("Authentication containers")).toHaveValue(
    "ou=groups,dc=lab,dc=internal",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent).id).toBe("0"));
  expect(posted(sent)).toMatchObject({
    type: "ldap",
    ldapauthcontainers: "ou=groups,dc=lab,dc=internal",
    ldap_read_properties: "on",
    sync_memberof: "on",
    sync_memberof_groups: ["admins"],
  });
});

test("the local database edits the password policy", async () => {
  const sent = serve();
  window.history.replaceState({}, "", "/system_authservers.php?act=edit&id=1");
  render(<SystemAuthservers />);
  const policy = await screen.findByLabelText(
    "Enable password policy constraints",
  );
  expect(screen.queryByLabelText("Duration")).toBeNull();
  await userEvent.click(policy);
  await userEvent.selectOptions(screen.getByLabelText("Duration"), "90");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent).id).toBe("1"));
  expect(posted(sent)).toMatchObject({
    enable_password_policy_constraints: "on",
    password_policy_duration: "90",
    password_policy_length: "8",
  });
});

test("a server is deleted after the page's question", async () => {
  const sent = serve();
  render(<SystemAuthservers />);
  const row = (await screen.findByText("Seed LDAP")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText("Do you really want to delete this Server?"),
  ).toBeVisible();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(posted(sent)).toEqual({ act: "del", id: "0" }));
});

test("the accounting port shows on load, as the stock script's init leaves it", async () => {
  const radius = {
    id: 1,
    name: "Seed RADIUS",
    type: "radius",
    description: "Radius",
    host: "radius.example.test",
    pconfig: {
      ...empty,
      type: "radius",
      name: "Seed RADIUS",
      radius_host: "radius.example.test",
      radius_srvcs: "auth",
      radius_auth_port: "1812",
      radius_acct_port: "",
    },
  };
  serve({
    ...page,
    servers: [
      ...page.servers.slice(0, 1),
      radius,
      ...page.servers.slice(1).map((server) => ({ ...server, id: 2 })),
    ],
  });
  window.history.replaceState({}, "", "/system_authservers.php?act=edit&id=1");
  render(<SystemAuthservers />);
  expect(await screen.findByLabelText("Accounting port value")).toBeVisible();
  await userEvent.selectOptions(
    screen.getByLabelText("Services offered"),
    "auth",
  );
  expect(screen.queryByLabelText("Accounting port value")).toBeNull();
});

test("on a phone the servers are cards: Add stays, a tap edits, Delete asks as a desktop does", async () => {
  phone();
  const sent = serve();
  render(<SystemAuthservers />);
  await screen.findByText("Seed LDAP");
  expect(document.querySelector("table")).toBeNull();
  const [first, ...others] = cardsOf(grids()[0]);
  const last = others.at(-1);
  if (!first || !last) throw new Error("no cards");
  expect(first).toHaveTextContent("ldap.example.test");
  expect(screen.getByRole("link", { name: "Add" })).toHaveAttribute(
    "href",
    "/system_authservers.php?act=new",
  );
  // Local Database, the last, has no delete, as on a desktop.
  await userEvent.click(within(last).getByRole("button", { name: "Actions" }));
  expect(
    screen.getAllByRole("menuitem").map((item) => item.textContent),
  ).toEqual(["Edit"]);
  await userEvent.keyboard("{Escape}");
  await userEvent.click(within(first).getByRole("button", { name: "Actions" }));
  expect(
    screen.getAllByRole("menuitem").map((item) => item.textContent),
  ).toEqual(["Edit", "Delete"]);
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText("Do you really want to delete this Server?"),
  ).toBeVisible();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(posted(sent)).toEqual({ act: "del", id: "0" }));
});

test("on a phone a tap on a server's card opens its editor, as the Edit link does", async () => {
  phone();
  serve();
  render(<SystemAuthservers />);
  await userEvent.click(await screen.findByText("Seed LDAP"));
  expect(window.location.search).toBe("?act=edit&id=0");
  expect(await screen.findByRole("button", { name: "Save" })).toBeVisible();
});
