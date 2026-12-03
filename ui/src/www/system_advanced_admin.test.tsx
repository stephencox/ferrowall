import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { SystemAdvancedAdmin } from "./system_advanced_admin";

const PAGE = "/ferrowall/www/system_advanced_admin.php";

const page = {
  pconfig: {
    webguiinterfaces: [],
    authmode: [],
    session_timeout: null,
    webguiproto: "http",
    webguiport: "8441",
    "ssl-certref": "6af95fb98f26c",
    compression: null,
    "ssl-ciphers": [],
    "ssl-hsts": false,
    disablehttpredirect: false,
    httpaccesslog: false,
    nodnsrebindcheck: false,
    nohttpreferercheck: false,
    noroot: false,
    quietlogin: false,
    disableconsolemenu: true,
    usevirtualterminal: false,
    sudo_allow_wheel: null,
    sudo_allow_group: null,
    user_allow_gen_token: [],
    althostnames: null,
    serialspeed: null,
    serialusb: false,
    primaryconsole: null,
    secondaryconsole: null,
    autologout: null,
    enablesshd: "enabled",
    sshport: null,
    sshinterfaces: [],
    "ssh-kex": [],
    "ssh-ciphers": [],
    "ssh-macs": [],
    "ssh-keys": [],
    "ssh-keysig": [],
    "ssh-rekeylimit": "",
    sshpasswordauth: true,
    sshdpermitrootlogin: true,
    deployment: "",
    loglighttpd: true,
  },
  interfaces: [{ name: "lan", descr: "LAN" }],
  certs: [{ refid: "6af95fb98f26c", descr: "Web GUI TLS certificate" }],
  authmodes: ["Local Database"],
  ciphers: {
    TLS_AES_128_GCM_SHA256: { description: "TLS_AES_128_GCM_SHA256" },
  },
  ssh: {
    kex: ["curve25519-sha256"],
    cipher: ["aes256-gcm@openssh.com"],
    mac: ["hmac-sha2-256"],
    key: ["ssh-ed25519"],
    "key-sig": ["ssh-ed25519"],
  },
  groups: ["admins"],
  rekey_limits: ["", "default 60s"],
};

function serve(saved: unknown) {
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(JSON.stringify(page), { status: 200 });
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify(saved), { status: 200 });
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) =>
  JSON.parse(
    sent.find(({ url, method }) => url === PAGE && method === "POST")?.body ??
      "{}",
  ) as Record<string, unknown>;

test("the page shows its sections and saves what the stock form posts", async () => {
  const sent = serve({
    result: "saved",
    savemsg: "The changes have been applied successfully.",
    failed_steps: [],
    restart_url: null,
  });
  render(<SystemAdvancedAdmin />);
  for (const section of [
    "Web GUI",
    "Secure Shell",
    "Console",
    "Shell",
    "Authentication",
    "Deployment",
  ])
    expect(await screen.findByRole("heading", { name: section })).toBeVisible();
  expect(screen.getByLabelText("TCP port")).toHaveValue("8441");
  // The protocol is a pair of radios; empty lists say what they mean.
  expect(screen.getByRole("radio", { name: "HTTP" })).toBeChecked();
  expect(screen.getAllByText("All (recommended)")).toHaveLength(2);
  // A chosen server is named as bootstrap-select names it.
  expect(screen.getAllByText("Local Database")).toHaveLength(1);
  await userEvent.selectOptions(
    screen.getByLabelText("Server"),
    "Local Database",
  );
  expect(screen.getAllByText("Local Database")).toHaveLength(2);
  await userEvent.deselectOptions(
    screen.getByLabelText("Server"),
    "Local Database",
  );
  // The SSH algorithms are behind their button; the sudo groups name wheel too.
  expect(screen.queryByLabelText("Key exchange algorithms")).toBeNull();
  await userEvent.click(
    screen.getByRole("button", { name: "Show cryptographic overrides" }),
  );
  expect(screen.getByLabelText("Key exchange algorithms")).toBeVisible();
  expect(
    [...screen.getByLabelText<HTMLSelectElement>("Sudo group").options].map(
      (option) => option.text,
    ),
  ).toEqual(["wheel", "wheel, admins"]);
  expect(screen.getByLabelText("Enable Secure Shell")).toBeChecked();
  // 26.7.10's text for Strict security.
  expect(
    screen.getByLabelText(
      "Make security stricter by running the web GUI as a non-root user. Requires a reboot to fully enforce file permissions.",
    ),
  ).not.toBeChecked();
  await userEvent.type(
    screen.getByLabelText("Alternate Hostnames"),
    "fw.example.test",
  );
  await userEvent.click(screen.getByLabelText("Disable DNS Rebinding Checks"));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText("The changes have been applied successfully."),
  ).toBeVisible();
  expect(posted(sent)).toMatchObject({
    webguiproto: "http",
    webguiport: "8441",
    "ssl-certref": "6af95fb98f26c",
    althostnames: "fw.example.test",
    nodnsrebindcheck: "yes",
    enablesshd: "yes",
    sshpasswordauth: "yes",
    sshdpermitrootlogin: "yes",
    disableconsolemenu: "yes",
    loglighttpd: "yes",
    deployment: "",
  });
  expect(posted(sent)).not.toHaveProperty("noroot");
});

test("the page warns before the web gui restarts", async () => {
  serve({
    result: "saved",
    savemsg: "The changes have been applied successfully.",
    failed_steps: [],
    restart_url: "http://127.0.0.1:8441/system_advanced_admin.php",
  });
  render(<SystemAdvancedAdmin />);
  await screen.findByLabelText("TCP port");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  const notice = await screen.findByRole("dialog", {
    name: "The changes have been applied successfully.",
  });
  expect(notice).toHaveTextContent(
    "The web GUI is reloading at the moment, please wait...",
  );
  expect(notice).toHaveTextContent("If the page does not reload go here:");
  expect(
    within(notice).getByRole("link", {
      name: "http://127.0.0.1:8441/system_advanced_admin.php",
    }),
  ).toHaveAttribute("href", "http://127.0.0.1:8441/system_advanced_admin.php");
});

test("the page shows phps messages", async () => {
  serve({
    result: "failed",
    input_errors: [
      "You must specify a valid web GUI protocol.",
      "Invalid compression value.",
    ],
  });
  render(<SystemAdvancedAdmin />);
  await screen.findByLabelText("TCP port");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  const alert = await screen.findByRole("alert");
  await waitFor(() =>
    expect(
      within(alert)
        .getAllByRole("listitem")
        .map((item) => item.textContent),
    ).toEqual([
      "You must specify a valid web GUI protocol.",
      "Invalid compression value.",
    ]),
  );
});
