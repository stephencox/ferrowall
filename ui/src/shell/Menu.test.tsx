import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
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
