/** `/ferrowall/shell`. */
export interface ShellFacts {
  user: string;
  hostname: string;
  language: string;
  php_gui: { protocol: "http" | "https"; port: string };
  /** The core's version (`opnsense-version -v`), for what a page renders from it. */
  product_version: string;
  /** The product's name, website and copyright (License). */
  product?: {
    name: string;
    website: string;
    copyright_years: string;
    copyright_owner: string;
  };
  /** The user's menu favourites as stored (the layout's `data-favorites`). */
  favorites?: unknown[];
  /** The update guard: the pages read-only here (paths), the versions, and why. */
  guard?: {
    installed: string;
    verified: string[];
    readonly: string[];
    message: string;
  };
}

/**
 * An entry of `/ferrowall/menu`: a menu item's getters, as `MenuController::menuToArray()`
 * names them, with whether the sidebar shows it.
 */
export interface MenuEntry {
  Id: string;
  VisibleName: string;
  Url: string;
  CssClass: string;
  Visibility: string;
  Selected: boolean;
  Children: MenuEntry[];
  isVisible: boolean;
}

/** An entry of `/api/core/menu/search`: a menu entry with its place in the menu. */
export interface MenuSearchItem extends MenuEntry {
  breadcrumb: string;
  depth: number;
}
