// File names of the screenshots: `<slug>-<width>-<scheme>.png`.

export const SHOT_SIZES = [
  { width: 1440, height: 1000 },
  { width: 390, height: 844 },
];
export const SCHEMES = ["light", "dark"];

/** `/ui/firewall/rules` becomes `ui-firewall-rules`. */
export function slug(url) {
  return url.replace(/[^a-z0-9]+/gi, "-").replace(/^-+|-+$/g, "") || "index";
}

export function shotName(url, width, scheme) {
  return `${slug(url)}-${width}-${scheme}.png`;
}
