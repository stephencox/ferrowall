import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { page, type Page, type Pages } from "../pages";
import { SIDEBAR, Themed } from "../theme";
import { Menu } from "./Menu";
import type { MenuEntry, ShellFacts } from "./types";

const shell: ShellFacts = {
  user: "root",
  hostname: "fw",
  language: "en_US",
  php_gui: { protocol: "https", port: "4443" },
  product_version: "26.7",
};

const entry = (Id: string, Url: string): MenuEntry => ({
  Id,
  VisibleName: Id,
  Url,
  CssClass: "",
  Visibility: "all",
  Selected: false,
  Children: [],
  isVisible: true,
});

test("the open page's menu item is tinted with the sidebar's selected colour", () => {
  const rules = entry("Rules", "/ui/firewall/filter");
  const firewall = { ...entry("Firewall", ""), Children: [rules] };
  render(
    <Themed>
      <Menu
        entries={[firewall]}
        trail={[firewall, rules]}
        shell={shell}
        pages={new Map()}
        favorites={[]}
      />
    </Themed>,
  );
  const item = screen.getByRole("link", { name: "Rules" });
  expect(item).toHaveClass("Mui-selected");
  expect(getComputedStyle(item).backgroundColor).toBe(SIDEBAR.selectedBg);
});

const Blank: Page = () => null;

function menuWith(url: string, loader: () => Promise<Page>) {
  const item = entry("Rules", url);
  const pages: Pages = new Map([["/ui/firewall/filter", page(loader)]]);
  const view = render(
    <Themed>
      <Menu
        entries={[item]}
        trail={[item]}
        shell={shell}
        pages={pages}
        favorites={[]}
      />
    </Themed>,
  );
  return { link: screen.getByRole("link", { name: "Rules" }), view };
}

afterEach(() => {
  vi.useRealTimers();
});

test("resting on a menu item loads its page", () => {
  vi.useFakeTimers();
  const loader = vi.fn(async () => Blank);
  const { link } = menuWith("/ui/firewall/filter", loader);
  fireEvent.mouseEnter(link);
  expect(loader).not.toHaveBeenCalled();
  act(() => {
    vi.advanceTimersByTime(100);
  });
  expect(loader).toHaveBeenCalledTimes(1);
});

test("passing over a menu item does not load its page", () => {
  vi.useFakeTimers();
  const loader = vi.fn(async () => Blank);
  const { link } = menuWith("/ui/firewall/filter", loader);
  fireEvent.mouseEnter(link);
  act(() => {
    vi.advanceTimersByTime(50);
  });
  fireEvent.mouseLeave(link);
  act(() => {
    vi.advanceTimersByTime(100);
  });
  expect(loader).not.toHaveBeenCalled();
});

test("focusing a menu item loads its page at once", () => {
  const loader = vi.fn(async () => Blank);
  const { link } = menuWith("/ui/firewall/filter", loader);
  fireEvent.focus(link);
  expect(loader).toHaveBeenCalledTimes(1);
});

test("a PHP GUI link loads nothing", () => {
  vi.useFakeTimers();
  const loader = vi.fn(async () => Blank);
  const { link } = menuWith("/ui/not/ported", loader);
  fireEvent.mouseEnter(link);
  fireEvent.focus(link);
  act(() => {
    vi.advanceTimersByTime(200);
  });
  expect(loader).not.toHaveBeenCalled();
});

test("a pending timer is cleared when the menu goes away", () => {
  vi.useFakeTimers();
  const loader = vi.fn(async () => Blank);
  const { link, view } = menuWith("/ui/firewall/filter", loader);
  fireEvent.mouseEnter(link);
  view.unmount();
  act(() => {
    vi.advanceTimersByTime(200);
  });
  expect(loader).not.toHaveBeenCalled();
});
