import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { type ListColumn, ListTable } from "./ListTable";

interface Item {
  name: string;
  state: string;
  size: string;
}

const items: Item[] = [
  { name: "alpha", state: "up", size: "10" },
  { name: "beta", state: "down", size: "20" },
];

const columns: ListColumn<Item>[] = [
  { id: "name", header: "Name", cell: (row) => row.name },
  {
    id: "state",
    header: "State",
    cell: (row) => <span>{row.state}</span>,
    card: "status",
  },
  {
    id: "size",
    header: "Size",
    cell: (row) => row.size,
    cellProps: { align: "right" },
    headerProps: { align: "right" },
  },
  {
    id: "commands",
    header: "Commands",
    cell: (row) => <button type="button">{`remove ${row.name}`}</button>,
    card: "hide",
  },
];

/** `matchMedia` answering MUI's `sm` query: `wide` is a desktop, otherwise a phone. */
function viewport(wide: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: wide,
    media: query,
    onchange: null,
    addListener: () => undefined,
    removeListener: () => undefined,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    dispatchEvent: () => false,
  }));
}

const cardOf = (element: HTMLElement) => {
  const card = element.closest<HTMLElement>("[data-card]");
  if (!card) throw new Error("no card");
  return card;
};

describe("on a desktop", () => {
  // At or above MUI's `sm` breakpoint: `(min-width:600px)` matches.
  beforeEach(() => viewport(true));

  test("on a desktop it draws the page's table", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        tableProps={{ "aria-label": "Packages" }}
      />,
    );
    const table = screen.getByRole("table", { name: "Packages" });
    expect(table.closest("[data-grid]")).not.toBeNull();
    expect(
      within(table)
        .getAllByRole("columnheader")
        .map((header) => header.textContent),
    ).toEqual(["Name", "State", "Size", "Commands"]);
    const body = table.querySelector("tbody");
    if (!body) throw new Error("no body");
    const rows = within(body).getAllByRole("row");
    expect(rows).toHaveLength(2);
    expect(
      within(rows[0] as HTMLElement)
        .getAllByRole("cell")
        .map((cell) => cell.textContent),
    ).toEqual(["alpha", "up", "10", "remove alpha"]);
    expect(within(table).getByText("10")).toHaveClass(
      "MuiTableCell-alignRight",
    );
    expect(within(table).getByText("Size")).toHaveClass(
      "MuiTableCell-alignRight",
    );
    expect(document.querySelector("[data-card]")).toBeNull();
  });

  test("detail shows under an open row", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        detail={(row) => (row.name === "alpha" ? "alpha's ranges" : undefined)}
      />,
    );
    const detail = screen.getByText("alpha's ranges");
    expect(detail.tagName).toBe("TD");
    expect(detail).toHaveAttribute("colspan", String(columns.length));
    expect(screen.getAllByRole("row")).toHaveLength(1 + 2 + 1);
  });

  test("an empty list shows the page's empty text across the table", () => {
    render(
      <ListTable
        columns={columns}
        rows={[]}
        rowKey={(row) => row.name}
        empty="No results found!"
        footer={[[{ node: "Total" }, { node: "3" }]]}
      />,
    );
    const empty = screen.getByText("No results found!");
    expect(empty.tagName).toBe("TD");
    expect(empty).toHaveAttribute("colspan", String(columns.length));
    const footer = document.querySelector("tfoot");
    if (!footer) throw new Error("no footer");
    expect(
      within(footer)
        .getAllByRole("cell")
        .map((cell) => cell.textContent),
    ).toEqual(["Total", "3"]);
  });

  test("rowProps reaches the desktop row", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        rowProps={(row) => ({
          className: row.state === "down" ? "blocked" : undefined,
        })}
      />,
    );
    expect(screen.getByText("beta").closest("tr")).toHaveClass("blocked");
    expect(screen.getByText("alpha").closest("tr")).not.toHaveClass("blocked");
  });

  test("footer cells carry their props, one footer row each", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        footer={[
          [
            { node: "Total", props: { colSpan: 2 } },
            { node: "30", props: { align: "right" } },
          ],
          [{ node: "Upgrade" }],
        ]}
      />,
    );
    const footer = document.querySelector("tfoot");
    if (!footer) throw new Error("no footer");
    expect(within(footer).getAllByRole("row")).toHaveLength(2);
    expect(within(footer).getByText("Total")).toHaveAttribute("colspan", "2");
    expect(within(footer).getByText("30")).toHaveClass(
      "MuiTableCell-alignRight",
    );
    expect(within(footer).getByText("Upgrade").tagName).toBe("TD");
  });

  test("a null footer entry still draws an empty desktop cell", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        footer={[[{ node: null }, { node: "Upgrade" }]]}
      />,
    );
    const footer = document.querySelector("tfoot");
    if (!footer) throw new Error("no footer");
    expect(
      within(footer)
        .getAllByRole("cell")
        .map((cell) => cell.textContent),
    ).toEqual(["", "Upgrade"]);
  });

  test("detailCells draws the detail row's own cells", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        detail={(row) => (row.name === "alpha" ? "phone queues" : undefined)}
        detailCells={(row) =>
          row.name === "alpha"
            ? [
                { node: null, props: { colSpan: 3 } },
                { node: "alpha queues", props: { colSpan: 4 } },
              ]
            : undefined
        }
      />,
    );
    const nested = screen.getByText("alpha queues");
    expect(nested).toHaveAttribute("colspan", "4");
    expect(nested.previousElementSibling).toHaveAttribute("colspan", "3");
    expect(nested.closest("tr")?.children).toHaveLength(2);
    expect(screen.queryByText("phone queues")).toBeNull();
  });

  test("detail drawing nothing adds no row", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        detail={(row) => (row.name === "alpha" ? false : "")}
      />,
    );
    expect(screen.getAllByRole("row")).toHaveLength(1 + 2);
  });

  test("tail rows follow the data rows", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        tail={[
          [
            {
              node: <a href="/plugins">Click to view the community plugins.</a>,
              props: { colSpan: 4 },
            },
          ],
        ]}
      />,
    );
    const link = screen.getByRole("link", {
      name: "Click to view the community plugins.",
    });
    const cell = link.closest("td");
    expect(cell).toHaveAttribute("colspan", "4");
    const body = document.querySelector("tbody");
    expect(body?.lastElementChild).toBe(cell?.parentElement);
    expect(body?.children).toHaveLength(3);
  });

  test("head is on a desktop and phoneHead is not", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        head={
          <tr>
            <td>search heading</td>
          </tr>
        }
        phoneHead={<button type="button">Add</button>}
      />,
    );
    expect(screen.getByText("search heading").closest("thead")).not.toBeNull();
    expect(screen.queryByRole("button", { name: "Add" })).toBeNull();
  });

  test("bare draws no header row, and bodyProps reaches the body", () => {
    render(
      <ListTable
        bare
        bodyProps={{ title: "mono" }}
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
      />,
    );
    expect(document.querySelector("thead")).toBeNull();
    expect(document.querySelector("tbody")).toHaveAttribute("title", "mono");
  });

  test("a one-column empty row has no colspan, as the page drew it", () => {
    render(
      <ListTable
        columns={[
          { id: "name", header: "Name", cell: (row: Item) => row.name },
        ]}
        rows={[]}
        rowKey={(row) => row.name}
        empty="Nothing"
      />,
    );
    expect(screen.getByText("Nothing")).not.toHaveAttribute("colspan");
  });
});

describe("labelled columns", () => {
  const cols: ListColumn<Item>[] = [
    { id: "name", header: "Name", cell: (row) => row.name },
    { id: "size", header: "Size", cell: (row) => row.size, card: "labelled" },
    {
      id: "state",
      header: "State",
      cell: (row) => row.state,
      card: "labelled",
    },
  ];

  test("on a phone a labelled value reads header: value", () => {
    viewport(false);
    render(
      <ListTable columns={cols} rows={items} rowKey={(row) => row.name} />,
    );
    const [first] = document.querySelectorAll<HTMLElement>("[data-card]");
    expect(first).toHaveTextContent("Size: 10");
    expect(first).toHaveTextContent("State: up");
  });

  test("an empty labelled value keeps its header, so the next stays put", () => {
    viewport(false);
    render(
      <ListTable
        columns={cols}
        rows={[{ name: "gamma", state: "up", size: "" }]}
        rowKey={(row) => row.name}
      />,
    );
    const [card] = document.querySelectorAll<HTMLElement>("[data-card]");
    expect(card?.textContent).toContain("Size: ");
    expect(card?.textContent).toContain("State: up");
    expect(card?.textContent?.indexOf("Size")).toBeLessThan(
      card?.textContent?.indexOf("State") ?? 0,
    );
  });

  test("a labelled column with no header shows its bare value", () => {
    viewport(false);
    render(
      <ListTable
        columns={[
          { id: "name", header: "Name", cell: (row: Item) => row.name },
          {
            id: "size",
            header: null,
            cell: (row: Item) => row.size,
            card: "labelled",
          },
          {
            id: "state",
            header: "",
            cell: (row: Item) => row.state,
            card: "labelled",
          },
        ]}
        rows={items}
        rowKey={(row) => row.name}
      />,
    );
    const [first] = document.querySelectorAll<HTMLElement>("[data-card]");
    expect(first?.textContent).toContain("10");
    expect(first?.textContent).toContain("up");
    expect(first?.textContent).not.toContain(": ");
  });

  test("on a desktop the cell is the value alone", () => {
    viewport(true);
    render(
      <ListTable columns={cols} rows={items} rowKey={(row) => row.name} />,
    );
    expect(screen.getByText("10").tagName).toBe("TD");
    expect(screen.queryByText(/Size: /)).toBeNull();
  });
});

describe("on a phone", () => {
  // Below MUI's `sm` breakpoint: `(min-width:600px)` doesn't match.
  beforeEach(() => viewport(false));

  test("on a phone each row is a card", () => {
    render(
      <ListTable columns={columns} rows={items} rowKey={(row) => row.name} />,
    );
    expect(screen.queryByRole("table")).toBeNull();
    expect(document.querySelectorAll("[data-grid]")).toHaveLength(1);
    expect(document.querySelectorAll("[data-card]")).toHaveLength(items.length);
    const title = screen.getByText("alpha");
    const card = cardOf(title);
    expect(document.querySelector("[data-grid]")).toContainElement(card);
    // The status sits beside the title; the rest go on line two.
    expect(within(card).getByText("up").parentElement).toBe(
      title.parentElement,
    );
    expect(within(card).getByText("10")).toBeVisible();
    expect(screen.queryByText("remove alpha")).toBeNull();
  });

  test("the column marked title is the card's title", () => {
    render(
      <ListTable
        columns={[
          { id: "size", header: "Size", cell: (row: Item) => row.size },
          {
            id: "name",
            header: "Name",
            cell: (row: Item) => row.name,
            card: "title",
          },
          { id: "state", header: "State", cell: (row: Item) => row.state },
        ]}
        rows={items}
        rowKey={(row) => row.name}
      />,
    );
    const card = cardOf(screen.getByText("alpha"));
    expect(within(card).getByText("10 · up")).toBeVisible();
  });

  test("the card's Actions menu runs the row's commands", async () => {
    const remove = vi.fn();
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        commands={(row) => [
          { command: "edit", label: "Edit", run: () => undefined },
          { command: "delete", label: "Delete", run: () => remove(row.name) },
        ]}
      />,
    );
    const card = cardOf(screen.getByText("beta"));
    await userEvent.click(
      within(card).getByRole("button", { name: "Actions" }),
    );
    const menu = await screen.findByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(["Edit", "Delete"]);
    await userEvent.click(
      within(menu).getByRole("menuitem", { name: "Delete" }),
    );
    expect(remove).toHaveBeenCalledWith("beta");
  });

  test("a control in a cell is its own", async () => {
    const open = vi.fn();
    const install = vi.fn();
    const link = vi.fn();
    render(
      <ListTable
        columns={[
          { id: "name", header: "Name", cell: (row: Item) => row.name },
          {
            id: "action",
            header: "Action",
            cell: () => (
              <>
                <button type="button" onClick={install}>
                  Install
                </button>
                <a
                  href="/x"
                  onClick={(event) => {
                    event.preventDefault();
                    link();
                  }}
                >
                  Changelog
                </a>
              </>
            ),
          },
        ]}
        rows={[items[0] as Item]}
        rowKey={(row) => row.name}
        open={open}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Install" }));
    expect(install).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("link", { name: "Changelog" }));
    expect(link).toHaveBeenCalledTimes(1);
    expect(open).not.toHaveBeenCalled();
    await userEvent.click(screen.getByText("alpha"));
    expect(open).toHaveBeenCalledWith(items[0]);
  });

  test("an empty list on a phone shows the empty text and the footer", () => {
    render(
      <ListTable
        columns={columns}
        rows={[]}
        rowKey={(row) => row.name}
        empty="No results found!"
        footer={[[{ node: "Total" }, { node: "3" }]]}
      />,
    );
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByText("No results found!")).toBeVisible();
    expect(screen.getByText("Total")).toBeVisible();
    expect(screen.getByText("3")).toBeVisible();
    expect(screen.getByText("Total").closest("[data-grid]")).not.toBeNull();
  });

  test("a long unbroken value wraps", () => {
    const token = "x".repeat(200);
    render(
      <ListTable
        columns={[
          { id: "name", header: "Name", cell: (row: Item) => row.name },
          { id: "comment", header: "Comment", cell: () => token },
        ]}
        rows={[items[0] as Item]}
        rowKey={(row) => row.name}
      />,
    );
    const title = screen.getByText("alpha");
    const rest = screen.getByText(token);
    expect(title).toHaveStyle({ overflowWrap: "anywhere" });
    expect(rest).toHaveStyle({ overflowWrap: "anywhere" });
    expect(rest).toHaveStyle({ minWidth: "0" });
    expect(cardOf(rest)).toHaveStyle({ minWidth: "0" });
  });

  test("detail shows under an open row", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        detail={(row) =>
          row.name === "alpha" ? <span>alpha's ranges</span> : undefined
        }
      />,
    );
    expect(cardOf(screen.getByText("alpha's ranges"))).toBe(
      cardOf(screen.getByText("alpha")),
    );
    expect(screen.queryByRole("table")).toBeNull();
  });

  test("a child row's card is indented", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        isChild={(row) => row.name === "beta"}
      />,
    );
    expect(cardOf(screen.getByText("beta"))).toHaveStyle({
      marginLeft: "24px",
    });
    expect(cardOf(screen.getByText("alpha"))).toHaveStyle({
      marginLeft: "0px",
    });
  });

  test("phone selection", async () => {
    const flip = vi.fn();
    const all = vi.fn();
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        select={{
          checked: (row) => row.name === "alpha",
          onChange: flip,
          all: {
            checked: false,
            indeterminate: true,
            onChange: all,
            label: "Select / deselect all",
          },
        }}
      />,
    );
    const everything = screen.getByRole("checkbox", {
      name: "Select / deselect all",
    });
    expect(everything).toHaveAttribute("data-indeterminate", "true");
    expect(everything.closest("[data-card]")).toBeNull();
    expect(everything.closest("[data-grid]")).not.toBeNull();
    await userEvent.click(everything);
    expect(all).toHaveBeenCalledTimes(1);
    const beta = within(cardOf(screen.getByText("beta"))).getByRole("checkbox");
    expect(beta).not.toBeChecked();
    expect(
      within(cardOf(screen.getByText("alpha"))).getByRole("checkbox"),
    ).toBeChecked();
    await userEvent.click(beta);
    expect(flip).toHaveBeenCalledWith(items[1]);
  });
  test("select-all is not drawn when there are no rows", () => {
    render(
      <ListTable
        columns={columns}
        rows={[]}
        rowKey={(row) => row.name}
        select={{
          checked: () => false,
          onChange: () => undefined,
          all: {
            checked: false,
            onChange: () => undefined,
            label: "Select / deselect all",
          },
        }}
      />,
    );
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  test("the phone footer puts each footer row on its own line", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        footer={[
          [{ node: "Total", props: { colSpan: 2 } }, { node: "30" }],
          [{ node: null }, { node: "Upgrade" }],
        ]}
      />,
    );
    const total = screen.getByText("Total");
    const upgrade = screen.getByText("Upgrade");
    expect(screen.getByText("30").parentElement).toBe(total.parentElement);
    expect(upgrade.parentElement).not.toBe(total.parentElement);
    expect(upgrade.parentElement?.children).toHaveLength(1);
    expect(total.closest("[data-card]")).toBeNull();
  });

  test("detailCells are the desktop's; the card shows detail", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        detail={(row) => (row.name === "alpha" ? "phone queues" : undefined)}
        detailCells={() => [{ node: "alpha queues" }]}
      />,
    );
    expect(cardOf(screen.getByText("phone queues"))).toBe(
      cardOf(screen.getByText("alpha")),
    );
    expect(screen.queryByText("alpha queues")).toBeNull();
  });

  test("a tail row's link stays a link after the cards", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        tail={[
          [
            {
              node: <a href="/plugins">Click to view the community plugins.</a>,
              props: { colSpan: 4 },
            },
          ],
        ]}
      />,
    );
    const link = screen.getByRole("link", {
      name: "Click to view the community plugins.",
    });
    expect(link.tagName).toBe("A");
    expect(link).toHaveAttribute("href", "/plugins");
    expect(link.closest("[data-card]")).toBeNull();
    expect(link.closest("[data-grid]")).not.toBeNull();
    expect(screen.queryByRole("table")).toBeNull();
  });

  test("phoneHead is on a phone and head is not", () => {
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        head={
          <tr>
            <td>search heading</td>
          </tr>
        }
        phoneHead={<button type="button">Add</button>}
      />,
    );
    const add = screen.getByRole("button", { name: "Add" });
    expect(add.closest("[data-grid]")).not.toBeNull();
    expect(add.closest("[data-card]")).toBeNull();
    expect(screen.queryByText("search heading")).toBeNull();
    expect(screen.queryByRole("table")).toBeNull();
  });
});

describe("the status prop", () => {
  const status = (row: Item) => <b>{`is ${row.state}`}</b>;

  test("a phone's card shows it in place of a status column", () => {
    viewport(false);
    render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        status={status}
      />,
    );
    const card = cardOf(screen.getByText("alpha"));
    expect(within(card).getByText("is up")).toBeVisible();
    expect(within(card).queryByText("up")).toBeNull();
  });

  test("without it the status column is the card's status", () => {
    viewport(false);
    render(
      <ListTable columns={columns} rows={items} rowKey={(row) => row.name} />,
    );
    expect(
      within(cardOf(screen.getByText("alpha"))).getByText("up"),
    ).toBeVisible();
  });

  test("a desktop draws the same table with it", () => {
    viewport(true);
    const plain = render(
      <ListTable columns={columns} rows={items} rowKey={(row) => row.name} />,
    ).container.innerHTML;
    document.body.replaceChildren();
    const withStatus = render(
      <ListTable
        columns={columns}
        rows={items}
        rowKey={(row) => row.name}
        status={status}
      />,
    ).container.innerHTML;
    expect(withStatus).toBe(plain);
  });
});
