import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { lazy } from "react";
import { beforeEach, describe, expect, test } from "vitest";
import type { Page } from "../pages";
import { answer, stubFetch } from "../test/recorded";
import { Shell } from "./Shell";

const facts = {
  user: "root",
  hostname: "labgate.internal",
  language: "en_US",
  php_gui: { protocol: "https", port: "443" },
  product_version: "26.7",
};

function serve() {
  return stubFetch(({ url }) => {
    if (url === "/ferrowall/shell")
      return new Response(JSON.stringify(facts), { status: 200 });
    if (url === "/ferrowall/translations")
      return new Response("{}", { status: 200 });
    // Root's menu as the stock GUI gave it unescaped (to an API key), every entry
    // visible to root, as /ferrowall/menu gives it.
    if (url === "/ferrowall/menu") return answer("api_key_ok");
    if (url.startsWith("/api/core/menu/search"))
      return answer("api_session_menu_search");
    return new Response("", { status: 404 });
  });
}

function Firmware({ tab }: { tab: string }) {
  return (
    <>
      <p>firmware page, tab {tab}</p>
      <input aria-label="draft" />
    </>
  );
}
function Broken(): never {
  throw new Error("the page broke");
}
const pages = new Map([
  ["/ui/core/firmware", lazy(() => Promise.resolve({ default: Firmware }))],
  [
    "/ui/core/tunables",
    lazy(() => Promise.resolve({ default: Broken as Page })),
  ],
]);

async function shown(path: string) {
  window.history.replaceState(null, "", path);
  serve();
  render(<Shell pages={pages} />);
  return screen.findByRole("navigation", { name: "Menu" });
}

describe("the shell", () => {
  beforeEach(() => {
    document.title = "";
  });

  test("the menu shows the visible tree", async () => {
    const menu = await shown("/ui/core/firmware#status");
    for (const name of ["Lobby", "Reporting", "System", "Firewall", "Power"])
      expect(within(menu).getByText(name)).toBeInTheDocument();
    // Decoded, as the stock menu shows it.
    expect(within(menu).getByText("Dnsmasq DNS & DHCP")).toBeInTheDocument();
    // Hidden entries only select their parents.
    expect(within(menu).queryByText("FilterRef")).toBeNull();
    expect(
      menu.querySelector('[data-menu-url="/ui/firewall/filter#*"]'),
    ).toBeNull();
    // The selected entry's section is open.
    expect(within(menu).getByRole("link", { name: "Status" })).toBeVisible();
  });

  test("an entry with its own page is a link, its children not drawn", async () => {
    const menu = await shown("/ui/core/firmware#status");
    // Firewall: Rules has a page and children (LAN, and a hidden pattern entry), and the
    // stock sidebar shows it as one link.
    const rules = menu.querySelector('[data-menu-url="/ui/firewall/filter"]');
    expect(rules?.textContent).toBe("Rules");
    expect(
      menu.querySelector(
        '[data-menu-url="/ui/firewall/filter/#interface=lan"]',
      ),
    ).toBeNull();
  });

  test("only what the user may open shows, and the sections holding it", async () => {
    window.history.replaceState(null, "", "/ui/core/firmware");
    const link = (Id: string, Url: string, isVisible: boolean) => ({
      Id,
      VisibleName: Id,
      Url,
      CssClass: "",
      Visibility: "all",
      Selected: false,
      Children: [],
      isVisible,
    });
    const menu = [
      {
        ...link("Firewall", "", false),
        Children: [link("Rules", "/ui/firewall/filter", false)],
      },
      {
        ...link("Help", "", true),
        Children: [link("Documentation", "https://docs.opnsense.org/", true)],
      },
    ];
    stubFetch(({ url }) =>
      url === "/ferrowall/menu"
        ? new Response(JSON.stringify(menu), { status: 200 })
        : url === "/ferrowall/shell"
          ? new Response(JSON.stringify(facts), { status: 200 })
          : new Response("{}", { status: 200 }),
    );
    render(<Shell pages={pages} />);
    const nav = await screen.findByRole("navigation", { name: "Menu" });
    expect(within(nav).queryByText("Firewall")).toBeNull();
    expect(within(nav).queryByText("Rules")).toBeNull();
    expect(within(nav).getByText("Help")).toBeInTheDocument();
    expect(within(nav).getByText("Documentation")).toBeInTheDocument();
    const docs = nav.querySelector<HTMLAnchorElement>(
      '[data-menu-url="https://docs.opnsense.org/"]',
    );
    expect(docs?.getAttribute("href")).toBe("https://docs.opnsense.org/");
    expect(docs?.target).toBe("_blank");
  });

  test("menu names and URLs are shown as the server sends them", async () => {
    window.history.replaceState(null, "", "/ui/core/firmware");
    const entry = {
      Id: "Plugin",
      VisibleName: "Tom &lt;&amp;&gt; Jerry",
      Url: "/ui/plugin/page?a=1&section=x",
      CssClass: "",
      Visibility: "all",
      Selected: false,
      Children: [],
      isVisible: true,
    };
    const menu = [
      {
        ...entry,
        Id: "Services",
        VisibleName: "Services",
        Url: "",
        Children: [entry],
      },
    ];
    stubFetch(({ url }) =>
      url === "/ferrowall/menu"
        ? new Response(JSON.stringify(menu), { status: 200 })
        : url === "/ferrowall/shell"
          ? new Response(JSON.stringify(facts), { status: 200 })
          : new Response("{}", { status: 200 }),
    );
    render(<Shell pages={pages} />);
    const nav = await screen.findByRole("navigation", { name: "Menu" });
    expect(
      nav.querySelector('[data-menu-url="/ui/plugin/page?a=1&section=x"]'),
    ).not.toBeNull();
    expect(
      within(nav).getByText("Tom &lt;&amp;&gt; Jerry"),
    ).toBeInTheDocument();
  });

  test("moving to another tab of the same page keeps the page", async () => {
    await shown("/ui/core/firmware#status");
    const input = await screen.findByLabelText("draft");
    await userEvent.type(input, "unsaved");
    await userEvent.click(screen.getByRole("link", { name: "Plugins" }));
    expect(await screen.findByText("firmware page, tab plugins")).toBeVisible();
    expect(screen.getByLabelText("draft")).toHaveValue("unsaved");
  });

  test("menu entries link where they belong", async () => {
    const menu = await shown("/ui/core/firmware#status");
    const link = (url: string) =>
      menu.querySelector<HTMLAnchorElement>(`[data-menu-url="${url}"]`);
    expect(link("/ui/core/firmware#plugins")?.getAttribute("href")).toBe(
      "/ui/core/firmware#plugins",
    );
    expect(link("/ui/core/firmware#plugins")?.target).toBe("");
    const unported = link("/ui/cron");
    expect(unported?.getAttribute("href")).toBe(
      `https://${window.location.hostname}:443/ui/cron`,
    );
    expect(unported?.target).toBe("_blank");
    expect(unported?.rel).toContain("noopener");
    expect(link("/index.php?logout")?.getAttribute("href")).toBe(
      "/index.php?logout",
    );
    expect(link("/index.php?logout")?.target).toBe("");
  });

  test("clicking a page's entry opens it in place", async () => {
    const menu = await shown("/ui/core/firmware#status");
    expect(await screen.findByText("firmware page, tab status")).toBeVisible();
    await userEvent.click(within(menu).getByRole("link", { name: "Plugins" }));
    expect(await screen.findByText("firmware page, tab plugins")).toBeVisible();
    expect(window.location.hash).toBe("#plugins");
  });

  test("the breadcrumbs name the selected path", async () => {
    await shown("/ui/core/firmware#status");
    expect(
      await screen.findByRole("heading", { name: "System: Firmware: Status" }),
    ).toBeVisible();
    expect(document.title).toBe(
      "Status | Firmware | System | labgate.internal",
    );
  });

  test("the header names the host and the user", async () => {
    await shown("/ui/core/firmware#status");
    const banner = screen.getByRole("banner");
    expect(await within(banner).findByText("labgate.internal")).toBeVisible();
    expect(within(banner).getByText("root")).toBeVisible();
  });

  test("the search lists matching entries", async () => {
    await shown("/ui/core/firmware#status");
    const search = screen.getByRole("combobox", { name: "Search" });
    await userEvent.type(search, "rule");
    const options = await screen.findAllByRole("option");
    // Entries that open something; "Firewall" and "Firewall: Shaper" only group them.
    expect(options.map((option) => option.textContent)).toEqual([
      "Firewall: Rules: LAN",
      "Firewall: Rules",
      "Firewall: Shaper: Rules",
    ]);
  });

  test("a path with no page offers the PHP GUI", async () => {
    await shown("/ui/cron");
    expect(
      await screen.findByRole("heading", { name: "System: Settings: Cron" }),
    ).toBeVisible();
    expect(screen.getByText("This page opens in the PHP GUI.")).toBeVisible();
    const open = screen.getByRole("link", { name: "Open in the PHP GUI" });
    expect(open).toHaveAttribute(
      "href",
      `https://${window.location.hostname}:443/ui/cron`,
    );
  });

  test("a page that throws keeps the menu", async () => {
    const menu = await shown("/ui/core/tunables");
    expect(await screen.findByText("the page broke")).toBeVisible();
    expect(within(menu).getByText("System")).toBeVisible();
  });
});
