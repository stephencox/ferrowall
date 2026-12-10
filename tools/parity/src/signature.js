// Runs inside the page (Playwright's page.evaluate): reads what a person sees on the screen.
// It must stay self-contained, since it is serialised into the page without its imports.

/**
 * @param {{ key: string, mark: number }} args `mark` is the performance.now() value from when
 *   the page started loading; earlier API calls belong to the previous page.
 */
export async function signature({ key, mark }) {
  const root =
    document.querySelector("#main") ||
    document.querySelector(".page-content-main") ||
    document.body;
  const visible = (el) =>
    !!(
      el &&
      (el.offsetWidth ||
        el.offsetHeight ||
        el.getClientRects().length ||
        getComputedStyle(el).display === "contents")
    );
  const skipped = new Set(["SELECT", "SCRIPT", "STYLE"]);
  // Element boundaries that separate pieces of text (controls and blocks); inline markup joins.
  const breaks = new Set([
    "BUTTON",
    "INPUT",
    "LABEL",
    "DIV",
    "TABLE",
    "TR",
    "TD",
    "TH",
    "UL",
    "OL",
    "LI",
    "P",
    "H1",
    "H2",
    "H3",
    "H4",
    "SECTION",
    "HEADER",
    "FOOTER",
    "NAV",
    "DL",
    "DT",
    "DD",
    "FORM",
    "FIELDSET",
    "LEGEND",
    "TEXTAREA",
    "BR",
  ]);
  const squash = (text) => text.replace(/\s+/g, " ").trim();

  /** The visible text of an element, as the separate pieces a reader sees. */
  const pieces = (element) => {
    const out = [""];
    const walk = (node) => {
      if (node.nodeType === Node.TEXT_NODE) {
        out[out.length - 1] += ` ${node.nodeValue}`;
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE || skipped.has(node.tagName))
        return;
      if (node !== element && !visible(node) && node.childNodes.length) return;
      const separate =
        node !== element &&
        (breaks.has(node.tagName) ||
          node.classList.contains("bootstrap-select") ||
          node.classList.contains("btn-group") ||
          // a floated piece reads apart from what precedes it (26.7.10's form header puts
          // "full help" in a pull-right span beside "advanced mode")
          node.classList.contains("pull-right") ||
          node.classList.contains("pull-left"));
      if (separate) out.push("");
      if (
        node.tagName === "INPUT" &&
        (node.type === "button" || node.type === "submit")
      )
        out[out.length - 1] += ` ${node.value}`;
      node.childNodes.forEach(walk);
      if (separate) out.push("");
    };
    walk(element);
    return out.map(squash).filter(Boolean);
  };
  const texts = (selector) =>
    [...root.querySelectorAll(selector)]
      .filter(visible)
      .flatMap(pieces)
      .filter((text) => text.length < 90);
  const optionText = (option) => squash(option.text);

  const selects = [...root.querySelectorAll("select")]
    .filter(
      (select) =>
        visible(select) || visible(select.closest(".bootstrap-select")),
    )
    .map((select) => ({
      multiple: select.multiple,
      options: [...select.options]
        .filter((option) => !option.disabled && option.style.display !== "none")
        .map(optionText),
      selected: [...select.selectedOptions].map(optionText),
    }));
  // ferrowall's column pickers build their option list only while open: open, read, close.
  for (const button of [
    ...root.querySelectorAll(
      '.services-colpick > button[aria-expanded="false"]',
    ),
  ].filter(visible)) {
    button.click();
    await new Promise((resolve) => setTimeout(resolve, 80));
    const list = button.parentElement.querySelector("[role=listbox]");
    if (list) {
      const items = [...list.querySelectorAll("label")];
      selects.push({
        multiple: true,
        custom: true,
        options: items.map((label) => squash(label.textContent)),
        selected: items
          .filter((label) => label.querySelector("input")?.checked)
          .map((label) => squash(label.textContent)),
      });
    }
    button.click();
    await new Promise((resolve) => setTimeout(resolve, 30));
  }

  // The label of the row a control sits in: a table row's first cell, or the field's label.
  const rowLabel = (el) => {
    const cell = el.closest("tr")?.querySelector("td");
    if (cell && !cell.contains(el)) return pieces(cell).join(" ");
    const label = el
      .closest(".field, .fw-row, .row, [data-field]")
      ?.querySelector("label, .field-label, dt");
    if (label && !label.contains(el)) return pieces(label).join(" ");
    const own = el.closest("label");
    return own ? pieces(own).join(" ") : "";
  };
  // A box's own label: its wrapping <label>, a label[for], aria-label, the text after it, or its cell.
  const ownLabel = (el) => {
    const wrap = el.closest("label");
    const byFor = el.id
      ? root.querySelector(`label[for="${CSS.escape(el.id)}"]`)
      : null;
    const next =
      el.nextSibling?.nodeType === Node.TEXT_NODE
        ? el.nextSibling.nodeValue.trim()
        : "";
    const cell = el.closest("td");
    const cellText = cell
      ? pieces(cell).join(" ") ||
        (cell.nextElementSibling
          ? pieces(cell.nextElementSibling).join(" ")
          : "")
      : "";
    return (
      (wrap ? pieces(wrap).join(" ") : "") ||
      (byFor ? pieces(byFor).join(" ") : "") ||
      el.getAttribute("aria-label") ||
      next ||
      cellText
    );
  };

  // An open dialog is the screen being worked on (ferrowall's editors open over their list).
  const formRoot = [...document.querySelectorAll("dialog[open]")].pop() || root;
  const textual = ["text", "number", "email", "url", "tel", ""];
  const values = [...formRoot.querySelectorAll("input, textarea")]
    .filter(visible)
    .filter((el) => el.tagName === "TEXTAREA" || textual.includes(el.type))
    .filter(
      (el) =>
        !/search/i.test(el.placeholder || "") &&
        !el.closest(".search, .search-box, .bootgrid-header, .actionBar"),
    )
    .map((el) => el.value.trim())
    .filter(Boolean);
  // Ticked boxes outside grids, menus and closed sections; grid rows are counted below.
  const notFormState =
    "table thead, .bootgrid-table thead, .tabulator-header, .services-colmenu, [role=listbox], .system-picker, " +
    "details:not([open]), .dropdown-menu, .tabulator-row, .bootgrid-table tbody, .table-wrap tbody, [data-rowtoggle]";
  const checked = [
    ...formRoot.querySelectorAll(
      "input[type=checkbox], input[type=radio], [role=switch]",
    ),
  ]
    .filter(visible)
    .filter((el) => !el.closest(notFormState))
    .filter((el) =>
      el.getAttribute("role") === "switch"
        ? el.getAttribute("aria-checked") === "true"
        : el.checked,
    )
    .map((el) => ({ row: rowLabel(el), own: ownLabel(el) }));

  // Grid rows switched on and off: the stock rowtoggle icons, ferrowall's switches, buttons
  // and ModelGrid's row toggles.
  const toggles = [
    ...root.querySelectorAll(
      ".tabulator-row [class*=fa-check-square-o], .tabulator-row [class*=fa-square-o], " +
        ".bootgrid-table tbody [class*=fa-check-square-o], .bootgrid-table tbody [class*=fa-square-o], " +
        ".table-wrap tbody [role=switch], .table-wrap tbody button[title=Enabled], .table-wrap tbody button[title=Disabled], " +
        "[data-rowtoggle] input[type=checkbox]",
    ),
  ].filter(visible);
  const isOn = (el) => {
    if (el.getAttribute("role") === "switch")
      return el.getAttribute("aria-checked") === "true";
    if (el.tagName === "BUTTON") return el.title === "Enabled";
    if (el.tagName === "INPUT") return el.checked;
    return /fa-check-square-o/.test(el.className);
  };
  const rowsOn = toggles.filter(isOn).length;

  const api = [
    ...new Set(
      performance
        .getEntriesByType("resource")
        .filter((entry) => entry.startTime >= mark)
        .map((entry) => {
          try {
            return new URL(entry.name).pathname;
          } catch {
            return "";
          }
        })
        .filter((path) => path.startsWith("/api/")),
    ),
  ];

  return {
    key,
    side: location.port,
    url: location.href,
    title: document.title,
    heads: texts("h1,h2,h3,legend"),
    tabs: texts(".nav-tabs>li>a,nav.tabs a,[role=tab]"),
    th: texts("th"),
    labels: texts("label,form td:first-child,.field-label"),
    buttons: texts("button,input[type=button],input[type=submit],a.btn"),
    text: pieces(root).join(" | ").slice(0, 40000),
    selects,
    values,
    checked,
    rowsOn,
    rowsOff: toggles.length - rowsOn,
    api,
  };
}
