import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { grids, phone } from "../../test/phone";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { CoreBackupHistory } from "./backup_history";
import { CoreDefaults } from "./defaults";

const B = "/api/core/backup/";
const D = "/api/core/defaults/";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === `${B}providers`) return ok(recording("history_providers").body);
    if (url === `${B}backups/this`)
      return ok(recording("history_backups").body);
    if (url === `${B}diff/this/config-1795000003.3.xml/config-1795000002.2.xml`)
      return ok(recording("history_diff_later").body);
    if (url === `${B}diff/this/config-1795000002.2.xml/config-1795000001.1.xml`)
      return ok(recording("history_diff").body);
    if (url.startsWith(`${B}revert_backup/`) && method === "POST")
      return ok(recording("history_revert").body);
    if (url === `${D}get`) return ok(recording("history_defaults_get").body);
    if (url === `${D}get_installed_sections`)
      return ok(recording("history_defaults_sections").body);
    if (url === `${D}reset` && method === "POST")
      return ok(recording("history_defaults_reset").body);
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  sent.filter((request) => request.url === url && request.method === "POST");

test("the history and defaults pages load", async () => {
  const sent = serve();
  const { unmount } = render(<CoreBackupHistory />);
  // The newest backup against the one before it, as the view selects them.
  const changes = await screen.findByRole("table", {
    name: "Changes between selected versions",
  });
  expect(
    await within(changes).findByText(/^@@ -895,9 \+895,9 @@$/),
  ).toBeVisible();
  const added = within(changes)
    .getAllByRole("cell")
    .filter((cell) => cell.textContent?.startsWith("+"))[0];
  expect(added).toHaveAttribute("data-kind", "plus");
  // The XML reads as XML: both escapings undone.
  expect(within(changes).getAllByText(/^<\/OPNsense>$/)[0]).toBeVisible();
  // Another first backup moves the second one after it.
  await userEvent.selectOptions(
    screen.getByLabelText("Backup"),
    "config-1795000002.2.xml",
  );
  expect(screen.getByLabelText("Compare with")).toHaveValue(
    "config-1795000001.1.xml",
  );
  await userEvent.click(
    screen.getByRole("button", { name: "Revert to this configuration" }),
  );
  await userEvent.click(
    within(await screen.findByRole("dialog")).getByRole("button", {
      name: "Yes",
    }),
  );
  await waitFor(() =>
    expect(
      posted(sent, `${B}revert_backup/config-1795000002.2.xml`),
    ).toHaveLength(1),
  );
  unmount();

  render(<CoreDefaults tab="" />);
  expect(
    await screen.findByText("LAN IP address will be reset to 192.168.1.1"),
  ).toBeVisible();
  await userEvent.click(screen.getByRole("tab", { name: "Components" }));
  const sections = await screen.findByLabelText("Sections");
  await userEvent.selectOptions(sections, "OPNsense.cron");
  await userEvent.click(screen.getByRole("button", { name: "Reset" }));
  await userEvent.click(
    within(await screen.findByRole("dialog")).getByRole("button", {
      name: "Yes",
    }),
  );
  await waitFor(() => expect(posted(sent, `${D}reset`)).toHaveLength(1));
  expect(JSON.parse(posted(sent, `${D}reset`)[0]?.body ?? "{}")).toEqual({
    items: ["OPNsense.cron"],
  });
});

test("on a phone the diff is still one table, not cards", async () => {
  phone();
  serve();
  render(<CoreBackupHistory />);
  const changes = await screen.findByRole("table", {
    name: "Changes between selected versions",
  });
  await within(changes).findByText(/^@@ -895,9 \+895,9 @@$/);
  expect(grids()).toHaveLength(0);
  expect(document.querySelector("[data-card]")).toBeNull();
});
