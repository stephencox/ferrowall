// Which pages a run captures: `--only`'s (then without the linked files, as a partial run),
// else every page of pages.json but `--except`'s, with the linked files. Each keeps its index
// in pages.json as its key.

/**
 * @param {string[]} all pages.json's URLs, in order
 * @param {string[]} only the pages to run alone
 * @param {string[]} except the pages never to run
 * @returns {{pages: {key: string, url: string}[], files: boolean}}
 */
export function selectPages(all, only, except) {
  const chosen = new Set(only);
  const left = new Set(except);
  const pages = all
    .map((url, key) => ({ key: String(key), url }))
    .filter(
      ({ url }) => (chosen.size === 0 || chosen.has(url)) && !left.has(url),
    );
  return { pages, files: chosen.size === 0 };
}
