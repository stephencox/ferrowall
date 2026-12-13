import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { mediaStyle } from "../test/phone";
import { stubFetch, type Sent } from "../test/recorded";
import { DiagAuthentication } from "./diag_authentication";

const PAGE = "/ferrowall/www/diag_authentication.php";

function serve(answer: unknown) {
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(
        JSON.stringify({
          servers: ["Local Database", "Lab LDAP", "Lab RADIUS"],
        }),
      );
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify(answer));
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) =>
  JSON.parse(
    sent.find(({ url, method }) => url === PAGE && method === "POST")?.body ??
      "{}",
  ) as Record<string, unknown>;

test("the tester shows groups and properties", async () => {
  const sent = serve({
    result: "tested",
    user: "lisa",
    groups: ["admins", "staff"],
    masks: [
      ["*", []],
      ["ui/core/*", ["192.0.2.0/24", "198.51.100.0/24"]],
    ],
    properties: [
      ["dn", "uid=lisa,ou=people,dc=lab,dc=internal"],
      ["memberof", "cn=admins,ou=groups\ncn=staff,ou=groups"],
    ],
  });
  render(<DiagAuthentication />);
  await userEvent.selectOptions(
    await screen.findByLabelText("Authentication Server"),
    "Lab LDAP",
  );
  await userEvent.type(screen.getByLabelText("Username"), "lisa");
  await userEvent.type(screen.getByLabelText("Password"), "lisapass");
  await userEvent.click(screen.getByRole("button", { name: "Test" }));
  await waitFor(() =>
    expect(posted(sent)).toEqual({
      authmode: "Lab LDAP",
      username: "lisa",
      password: "lisapass",
      save: "Test",
    }),
  );
  const info = await screen.findByRole("status");
  expect(
    within(info).getByText("User: lisa authenticated successfully."),
  ).toBeVisible();
  expect(within(info).getByText("admins staff")).toBeVisible();
  const row = within(info).getByText("ui/core/*").closest("tr");
  if (!row) throw new Error("no row");
  const networks = within(row).getByText("192.0.2.0/24,198.51.100.0/24");
  expect(networks).toBeVisible();
  // The unbroken list wraps anywhere on a phone, and is as it was from md.
  expect(mediaStyle(networks, "(min-width:0px)")).toContain(
    "overflow-wrap: anywhere",
  );
  expect(mediaStyle(networks, "(min-width:900px)")).toContain(
    "overflow-wrap: normal",
  );
  expect(
    within(info).getByText("dn => uid=lisa,ou=people,dc=lab,dc=internal"),
  ).toBeVisible();
  expect(within(info).getByText("cn=staff,ou=groups")).toBeVisible();
  // The form keeps what was posted, as the page renders $_POST again.
  expect(screen.getByLabelText("Authentication Server")).toHaveValue(
    "Lab LDAP",
  );
  expect(screen.getByLabelText("Username")).toHaveValue("lisa");
});

test("a refused test shows the page's errors", async () => {
  serve({
    result: "failed",
    input_errors: ["Authentication failed.", "ldap_error: Invalid credentials"],
  });
  render(<DiagAuthentication />);
  await userEvent.type(await screen.findByLabelText("Username"), "lisa");
  await userEvent.type(screen.getByLabelText("Password"), "wrong");
  await userEvent.click(screen.getByRole("button", { name: "Test" }));
  const alert = await screen.findByRole("alert");
  expect(
    within(alert).getByText("ldap_error: Invalid credentials"),
  ).toBeVisible();
  expect(screen.queryByRole("status")).toBeNull();
  // print_input_errors()'s dismiss button: "×", and "Close" for screen readers.
  expect(within(alert).getByText("×")).toBeVisible();
  await userEvent.click(within(alert).getByRole("button", { name: "Close" }));
  expect(screen.queryByRole("alert")).toBeNull();
});
