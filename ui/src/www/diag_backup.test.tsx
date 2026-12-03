import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { DiagBackup } from "./diag_backup";

const PAGE = "/ferrowall/www/diag_backup.php";

const page = {
  pconfig: {
    backupcount: null,
    rebootafterrestore: true,
    keepconsole: true,
    flush_history: true,
    decrypt: false,
  },
  areas: [
    { id: "aliases,OPNsense.Firewall.Alias", name: "Aliases" },
    { id: "interfaces", name: "Interfaces" },
  ],
  providers: [],
  space_used: "3.7M",
};

function serve(answers: unknown[]) {
  const queue = [...answers];
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(JSON.stringify(page), { status: 200 });
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify(queue.shift()), { status: 200 });
    return new Response("", { status: 404 });
  });
}

const posts = (sent: Sent[]) =>
  sent
    .filter(({ url, method }) => url === PAGE && method === "POST")
    .map(({ body }) => JSON.parse(body ?? "{}") as Record<string, unknown>);

test("the backups page downloads and restores", async () => {
  const created = vi.fn(() => "blob:download");
  URL.createObjectURL = created;
  URL.revokeObjectURL = vi.fn();
  const clicked = vi
    .spyOn(HTMLAnchorElement.prototype, "click")
    .mockImplementation(() => undefined);
  const sent = serve([
    {
      result: "download",
      name: "config-labgate.internal-20261121.xml",
      content: "<opnsense/>",
    },
    {
      result: "saved",
      savemsg:
        'The configuration has been restored. Interfaces do not seem to match, please check the <a href="/ui/interfaces/assignment">assignments</a> now for missing devices.',
    },
  ]);
  render(<DiagBackup />);
  expect(await screen.findByText(/Current space used: 3\.7M/)).toBeVisible();

  // An encrypted download, with its confirmed password.
  await userEvent.click(
    screen.getByLabelText("Encrypt this configuration file."),
  );
  const [password, confirmation] = [
    screen.getAllByLabelText("Password")[0],
    screen.getByLabelText("Confirmation"),
  ];
  if (!password) throw new Error("no password");
  await userEvent.type(password, "pass-1");
  await userEvent.type(confirmation, "pass-1");
  await userEvent.click(
    screen.getByRole("button", { name: "Download configuration" }),
  );
  await waitFor(() => expect(clicked).toHaveBeenCalled());
  expect(posts(sent)[0]).toEqual({
    donotbackuprrd: "on",
    encrypt: "on",
    encrypt_password: "pass-1",
    encrypt_passconf: "pass-1",
    download: "Download configuration",
  });
  expect(created).toHaveBeenCalled();

  // Choosing an area warns once and stops the history flush.
  await userEvent.selectOptions(
    screen.getByLabelText("Restore areas:"),
    "interfaces",
  );
  const warning = await screen.findByRole("dialog");
  await userEvent.click(
    within(warning).getByRole("button", { name: "I know what I am doing" }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(
    screen.getByLabelText("Flush (full) local configuration history."),
  ).not.toBeChecked();
  // The file is read here and posted with the form; no reboot this time.
  await userEvent.upload(
    screen.getByLabelText("Configuration file"),
    new File(["<opnsense><system/></opnsense>"], "config.xml", {
      type: "text/xml",
    }),
  );
  await userEvent.click(
    screen.getByLabelText("Reboot after a successful restore."),
  );
  await userEvent.click(
    screen.getByRole("button", { name: "Restore configuration" }),
  );
  expect(
    await screen.findByRole("link", { name: "assignments" }),
  ).toHaveAttribute("href", "/ui/interfaces/assignment");
  expect(posts(sent)[1]).toEqual({
    keepconsole: "on",
    restorearea: ["interfaces"],
    conffile: "<opnsense><system/></opnsense>",
    conffile_name: "config.xml",
    restore: "Restore configuration",
  });
  clicked.mockRestore();
});

test("a provider's dropdown offers its choices and posts the chosen one", async () => {
  page.providers = [
    {
      id: "lab",
      name: "Lab",
      fields: [
        {
          name: "region",
          type: "dropdown",
          label: "Region",
          help: "",
          value: "eu",
          options: [
            ["us", "United States"],
            ["eu", "Europe"],
          ],
        },
      ],
    },
  ] as never;
  (page.pconfig as Record<string, unknown>).lab_region = "eu";
  const sent = serve([{ result: "saved" }]);
  render(<DiagBackup />);
  const region = await screen.findByLabelText<HTMLSelectElement>("Region");
  expect([...region.options].map((option) => option.text)).toEqual([
    "United States",
    "Europe",
  ]);
  expect(region.value).toBe("eu");
  await userEvent.selectOptions(region, "us");
  await userEvent.click(screen.getByRole("button", { name: "Setup/Test Lab" }));
  await waitFor(() =>
    expect(posts(sent)[0]).toEqual({ setup_lab: "yes", lab_region: "us" }),
  );
  // 26.7.10's text: the restore button is above it.
  expect(
    screen.getByText(
      "Open a configuration XML file and click the button above to restore the configuration.",
    ),
  ).toBeVisible();
  page.providers = [];
  delete (page.pconfig as Record<string, unknown>).lab_region;
});
