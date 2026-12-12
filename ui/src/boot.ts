// What a page load asks for before React renders: the shell's facts, the menu, the user's
// catalogue and the page's code all start at once, so none waits on another.
import { call } from "./api";
import { type Pages, preloadPage } from "./pages";
import type { MenuEntry, ShellFacts } from "./shell/types";

export type Boot = {
  shell: Promise<ShellFacts>;
  menu: Promise<MenuEntry[]>;
  translations: Promise<Record<string, string>>;
};

export function startBoot(pathname: string, registry?: Pages): Boot {
  const boot: Boot = {
    shell: call<ShellFacts>("GET", "/ferrowall/shell"),
    // /ferrowall/menu is not escaped (shell.rs), so its texts are used as they come.
    menu: call<MenuEntry[]>("GET", "/ferrowall/menu"),
    translations: call<Record<string, string>>(
      "GET",
      "/ferrowall/translations",
    ),
  };
  // A request that fails before anything waits on it (a network that is down) would be an
  // "Uncaught (in promise)" in the console: each gets a handler that does nothing. It is
  // added beside the promise, not in its place, so the shell, menu and catalogue still see
  // the failure when they wait on it.
  for (const promise of [boot.shell, boot.menu, boot.translations])
    promise.catch(() => {});
  preloadPage(pathname, registry);
  return boot;
}
