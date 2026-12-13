import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import { hexToRgb } from "@mui/material/styles";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import Stack from "@mui/material/Stack";
import Toolbar from "@mui/material/Toolbar";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";
import type { FormDefinition, FormGrid } from "../forms/types";
import { forgetAll } from "../lastData";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../test/recorded";
import { APPBAR_HEIGHT, Themed, theme } from "../theme";
import { ModelGrid } from "./ModelGrid";
import type { Row } from "./search";

const dialog = recordedForm("OPNsense/Cron/dialogEdit") as FormDefinition;
const grid = recordedForm("OPNsense/Cron/dialogEdit", "grid") as FormGrid;
const endpoints = {
  search: "/api/cron/settings/search_jobs",
  get: "/api/cron/settings/get_job/",
  add: "/api/cron/settings/add_job/",
  set: "/api/cron/settings/set_job/",
  del: "/api/cron/settings/del_job/",
  toggle: "/api/cron/settings/toggle_job/",
};

/** A recorded answer, its masked uuids made distinct again. */
function recorded(name: string): Response {
  let count = 0;
  const body = recording(name).body.replace(
    /<uuid>/g,
    () => `00000000-0000-4000-8000-00000000000${++count}`,
  );
  return new Response(body, {
    status: 200,
    headers: { "content-type": "application/json; charset=UTF-8" },
  });
}

function serve(routes: Record<string, (sent: Sent) => Response>) {
  return stubFetch((sent) => {
    const path = sent.url.replace(/[?].*$/, "");
    for (const [prefix, reply] of Object.entries(routes))
      if (path.startsWith(prefix)) return reply(sent);
    return new Response("", { status: 404 });
  });
}

function show() {
  render(
    <ModelGrid grid={grid} dialog={dialog} endpoints={endpoints} title="Job" />,
  );
}

const searches = (sent: Sent[]) =>
  sent.filter(({ url }) => url === endpoints.search).map(({ body }) => body);

describe("the grid", () => {
  test("the grid shows the recorded rows", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const table = await screen.findByRole("table");
    expect(
      within(table)
        .getAllByRole("columnheader")
        .map((header) => header.textContent),
    ).toEqual(
      expect.arrayContaining(["Enabled", "Description", "Command", "Minutes"]),
    );
    expect(await within(table).findByText("zeta")).toBeVisible();
    // The command's description, as the stock grid shows %command.
    expect(within(table).getAllByText("Firmware update check").length).toBe(2);
    expect(within(table).queryByText("<uuid>")).toBeNull();
  });

  test("a view's own commands column is where the commands go, as stock's: one Commands column", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    const withCommands: FormGrid = {
      ...grid,
      fields: [
        ...grid.fields,
        {
          "column-id": "commands",
          label: "Commands",
          formatter: "commands",
          sortable: "false",
        } as FormGrid["fields"][number],
      ],
    };
    render(
      <ModelGrid
        grid={withCommands}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        rowCommands={() => <span>row command</span>}
      />,
    );
    const table = await screen.findByRole("table");
    await within(table).findByText("zeta");
    const headers = within(table)
      .getAllByRole("columnheader")
      .map((header) => header.textContent);
    expect(headers.filter((text) => text === "Commands")).toHaveLength(1);
    expect(headers.at(-1)).toBe("Commands");
    const row = within(table).getByText("zeta").closest("tr");
    if (!row) throw new Error("no row");
    const cells = within(row).getAllByRole("cell");
    expect(cells).toHaveLength(headers.length);
    expect(
      within(cells.at(-1) as HTMLElement).getByText("row command"),
    ).toBeVisible();
    expect(
      within(cells.at(-1) as HTMLElement).getByRole("button", { name: "Edit" }),
    ).toBeVisible();
  });

  test("a text cell keeps to one line, cut off with an ellipsis, its full text on hover", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const text = await screen.findByText("zeta");
    expect(text).toHaveAttribute("title", "zeta");
    expect(text).toHaveStyle({
      whiteSpace: "nowrap",
      overflow: "hidden",
      textOverflow: "ellipsis",
    });
  });

  test("the search clears with its button; the grid maximizes and back", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    await screen.findByText("zeta");
    const search = screen.getByPlaceholderText("Search");
    expect(screen.queryByRole("button", { name: "Clear search" })).toBeNull();
    await userEvent.type(search, "zeta");
    await userEvent.click(screen.getByRole("button", { name: "Clear search" }));
    expect(screen.getByPlaceholderText("Search")).toHaveValue("");
    await userEvent.click(
      screen.getByRole("button", { name: "Maximize grid" }),
    );
    const maximized = await screen.findByRole("dialog");
    expect(within(maximized).getByText("zeta")).toBeVisible();
    await userEvent.click(
      within(maximized).getByRole("button", { name: "Minimize grid" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByText("zeta")).toBeVisible();
  });

  test("paging and sorting post what the stock grid posts", async () => {
    const page = JSON.parse(recording("cron_search_all").body) as Record<
      string,
      unknown
    >;
    const sent = serve({
      [endpoints.search]: () =>
        new Response(JSON.stringify({ ...page, rowCount: 50, total: 120 }), {
          status: 200,
        }),
    });
    show();
    await screen.findByText("zeta");
    // As the stock /ui/cron grid sent them in Chrome on the throwaway VM.
    expect(searches(sent)).toEqual(['{"current":1,"rowCount":50,"sort":{}}']);
    await userEvent.click(screen.getByRole("button", { name: "Description" }));
    await waitFor(() =>
      expect(searches(sent).at(-1)).toBe(
        '{"current":1,"rowCount":50,"sort":{"description":"asc"}}',
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Description" }));
    await waitFor(() =>
      expect(searches(sent).at(-1)).toBe(
        '{"current":1,"rowCount":50,"sort":{"description":"desc"}}',
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: /next page/i }));
    await waitFor(() =>
      expect(searches(sent).at(-1)).toBe(
        '{"current":2,"rowCount":50,"sort":{"description":"desc"}}',
      ),
    );
  });

  test("a page turned right after loading stays turned", async () => {
    const page = JSON.parse(recording("cron_search_all").body) as Record<
      string,
      unknown
    >;
    const sent = serve({
      [endpoints.search]: () =>
        new Response(JSON.stringify({ ...page, rowCount: 50, total: 120 }), {
          status: 200,
        }),
    });
    show();
    await screen.findByText("zeta");
    await userEvent.click(screen.getByRole("button", { name: /next page/i }));
    // Past the search delay, with nothing typed: still the second page.
    await new Promise((resolve) => setTimeout(resolve, 1300));
    expect(searches(sent).at(-1)).toBe('{"current":2,"rowCount":50,"sort":{}}');
  });

  test("the search phrase is sent", async () => {
    const sent = serve({
      [endpoints.search]: ({ body }) =>
        recorded(
          body?.includes("zeta") ? "cron_search_phrase" : "cron_search_all",
        ),
    });
    show();
    await screen.findByText("alpha & <b> job");
    await userEvent.type(screen.getByRole("searchbox"), "zeta");
    await waitFor(
      () =>
        expect(searches(sent).at(-1)).toBe(
          '{"current":1,"rowCount":50,"sort":{},"searchPhrase":"zeta"}',
        ),
      { timeout: 3000 },
    );
    await waitFor(() =>
      expect(screen.queryByText("alpha & <b> job")).toBeNull(),
    );
  });

  test("a description with an ampersand shows as typed", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    expect(await screen.findByText("alpha & <b> job")).toBeVisible();
    expect(document.querySelector("b")).toBeNull();
  });

  test("an empty search says so", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_empty") });
    show();
    expect(await screen.findByText("No results found")).toBeVisible();
  });

  test("before the first answer the grid shows its header and placeholder rows", async () => {
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        source={() => new Promise(() => undefined)}
      />,
    );
    const table = await screen.findByRole("table");
    expect(within(table).getAllByRole("columnheader").length).toBeGreaterThan(
      0,
    );
    expect(
      within(table).getByRole("progressbar", { name: "Loading" }),
    ).toBeInTheDocument();
  });

  test("a failed search offers Retry, which searches again", async () => {
    const answer = JSON.parse(recording("cron_search_all").body) as never;
    let calls = 0;
    const source = () => {
      calls += 1;
      return calls === 1
        ? Promise.reject(new Error("search broke"))
        : Promise.resolve(answer);
    };
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        source={source}
      />,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Retry" }));
    expect(await screen.findByText("alpha & <b> job")).toBeVisible();
    expect(calls).toBe(2);
  });

  test("one primary button: Apply when the grid has it, else Add", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    const { unmount } = render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        apply="/api/cron/service/reconfigure"
      />,
    );
    await screen.findByRole("table");
    expect(screen.getByRole("button", { name: "Apply" })).toHaveClass(
      "MuiButton-contained",
    );
    expect(screen.getByRole("button", { name: "Add" })).not.toHaveClass(
      "MuiButton-contained",
    );
    unmount();
    show();
    expect(await screen.findByRole("button", { name: "Add" })).toHaveClass(
      "MuiButton-contained",
    );
  });

  test("the edit dialog shows the recorded job", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job"),
    });
    show();
    const row = (await screen.findByText("zeta")).closest("tr") as HTMLElement;
    await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
    const edit = await screen.findByRole("dialog", { name: "Job" });
    const command =
      await within(edit).findByLabelText<HTMLSelectElement>("Command");
    expect(command.selectedOptions[0]?.text).toBe("Firmware update check");
    expect(within(edit).getByLabelText("Hours")).toHaveValue("1");
    expect(sent.at(-1)?.url).toBe(
      `${endpoints.get}00000000-0000-4000-8000-000000000002`,
    );
  });

  test("the page's query goes with each get", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job"),
    });
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        getQuery="connection=c1"
      />,
    );
    const row = (await screen.findByText("zeta")).closest("tr") as HTMLElement;
    await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
    await screen.findByRole("dialog", { name: "Job" });
    expect(sent.at(-1)?.url).toBe(
      `${endpoints.get}00000000-0000-4000-8000-000000000002?connection=c1`,
    );
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
    await screen.findByRole("dialog", { name: "Job" });
    expect(sent.at(-1)?.url).toBe(`${endpoints.get}?connection=c1`);
  });

  test("the page is told when its Apply has run", async () => {
    let applied = 0;
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      "/api/cron/service/reconfigure": () =>
        new Response('{"status":"ok"}', { status: 200 }),
    });
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        apply="/api/cron/service/reconfigure"
        onApplied={() => (applied += 1)}
      />,
    );
    await screen.findByText("zeta");
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(applied).toBe(1));
    expect(
      sent.filter(({ url }) => url === "/api/cron/service/reconfigure"),
    ).toHaveLength(1);
  });

  test("an Apply the service refused shows its message as a warning", async () => {
    serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      "/api/cron/service/reconfigure": () =>
        new Response(
          JSON.stringify({
            status: "failed",
            status_msg: 'Service "cron" failed to restart.',
          }),
          { status: 200 },
        ),
    });
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        apply="/api/cron/service/reconfigure"
      />,
    );
    await screen.findByText("zeta");
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    const warning = await screen.findByRole("alert");
    expect(warning).toHaveTextContent('Service "cron" failed to restart.');
  });

  test("an invalid add shows its messages in the dialog", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job_new"),
      [endpoints.add]: () => recorded("cron_add_invalid"),
    });
    show();
    await screen.findByText("zeta");
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
    const edit = await screen.findByRole("dialog", { name: "Job" });
    await within(edit).findByLabelText("Minutes");
    await userEvent.click(within(edit).getByRole("button", { name: "Save" }));
    expect(
      await within(edit).findByText(/Value needs to be between 0 and 59/),
    ).toBeVisible();
    expect(sent.at(-1)?.url).toBe(endpoints.add);
    expect(JSON.parse(sent.at(-1)?.body ?? "{}")).toHaveProperty(
      "job.minutes",
      "0",
    );
    expect(screen.getByRole("dialog", { name: "Job" })).toBeVisible();
  });

  test("the dialog's form search narrows the fields, and a failed save clears it", async () => {
    serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job_new"),
      [endpoints.add]: () => recorded("cron_add_invalid"),
    });
    show();
    await screen.findByText("zeta");
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
    const edit = await screen.findByRole("dialog", { name: "Job" });
    await within(edit).findByLabelText("Minutes");
    const search = within(edit).getByLabelText("Search form");
    await userEvent.type(search, "hours");
    expect(within(edit).getByLabelText("Hours")).toBeVisible();
    expect(within(edit).queryByLabelText("Minutes")).toBeNull();
    await userEvent.click(within(edit).getByRole("button", { name: "Save" }));
    expect(
      await within(edit).findByText(/Value needs to be between 0 and 59/),
    ).toBeVisible();
    expect(within(edit).getByLabelText("Search form")).toHaveValue("");
  });

  test("toggle and delete call their endpoints", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.toggle]: () => recorded("cron_toggle"),
      [endpoints.del]: () => recorded("cron_del"),
    });
    show();
    const row = (await screen.findByText("zeta")).closest("tr") as HTMLElement;
    await userEvent.click(
      within(row).getByRole("checkbox", { name: "Enabled" }),
    );
    await waitFor(() =>
      expect(sent.map(({ url }) => url)).toContain(
        `${endpoints.toggle}00000000-0000-4000-8000-000000000002`,
      ),
    );
    const toggled = sent.find(({ url }) => url.startsWith(endpoints.toggle));
    expect(toggled?.method).toBe("POST");
    expect(toggled?.body).toBe("{}");
    await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
    const confirm = await screen.findByRole("dialog");
    expect(within(confirm).getByText("Remove selected item(s)?")).toBeVisible();
    await userEvent.click(
      within(confirm).getByRole("button", { name: "Delete" }),
    );
    await waitFor(() =>
      expect(sent.map(({ url }) => url)).toContain(
        `${endpoints.del}00000000-0000-4000-8000-000000000002`,
      ),
    );
    // Each change reloads the rows.
    await waitFor(() => expect(searches(sent).length).toBe(3));
  });

  test("moving to another page drops the selection", async () => {
    const page = JSON.parse(recording("cron_search_all").body) as Record<
      string,
      unknown
    >;
    serve({
      [endpoints.search]: () =>
        new Response(JSON.stringify({ ...page, rowCount: 50, total: 120 }), {
          status: 200,
        }),
    });
    show();
    await screen.findByText("zeta");
    await userEvent.click(screen.getByRole("checkbox", { name: "Select all" }));
    expect(
      screen.getByRole("button", { name: "Delete selected" }),
    ).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: /next page/i }));
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Delete selected" }),
      ).toBeDisabled(),
    );
  });

  test("delete selected removes each selected row", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.del]: () => recorded("cron_del"),
    });
    show();
    await screen.findByText("zeta");
    await userEvent.click(screen.getByRole("checkbox", { name: "Select all" }));
    await userEvent.click(
      screen.getByRole("button", { name: "Delete selected" }),
    );
    const confirm = await screen.findByRole("dialog");
    await userEvent.click(
      within(confirm).getByRole("button", { name: "Delete" }),
    );
    await waitFor(() =>
      expect(
        sent
          .filter(({ url }) => url.startsWith(endpoints.del))
          .map(({ url }) => url),
      ).toEqual([
        `${endpoints.del}00000000-0000-4000-8000-000000000001`,
        `${endpoints.del}00000000-0000-4000-8000-000000000002`,
      ]),
    );
  });
});

describe("a list's last data", () => {
  // Each test starts from a session that has kept nothing.
  beforeEach(forgetAll);

  /** Fetch stubbed so each call waits until the test answers it, by its URL's start. */
  function held() {
    const pending: { url: string; reply: (response: Response) => void }[] = [];
    const sent: string[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(
        (url: string) =>
          new Promise<Response>((reply) => {
            sent.push(url);
            pending.push({ url, reply });
          }),
      ),
    );
    return {
      sent,
      answer(prefix: string, response: Response) {
        const at = pending.findIndex(({ url }) => url.startsWith(prefix));
        const [found] = pending.splice(at, 1);
        if (at < 0 || !found) throw new Error(`nothing sent to ${prefix}`);
        found.reply(response);
      },
    };
  }

  /** The recorded rows, their descriptions renamed: another answer to the same search. */
  function renamed(descriptions: string[]): Response {
    const answer = JSON.parse(recording("cron_search_all").body) as {
      rows: Row[];
    };
    return new Response(
      JSON.stringify({
        ...answer,
        rows: answer.rows.map((row, at) => ({
          ...row,
          uuid: `00000000-0000-4000-8000-00000000010${at}`,
          description: descriptions[at] ?? "",
        })),
      }),
      { status: 200 },
    );
  }

  const root = () => document.querySelector<HTMLElement>("[data-grid]");

  /** A first visit: the grid answered with the recorded rows (zeta among them), then left. */
  async function visited(props: Partial<Parameters<typeof ModelGrid>[0]> = {}) {
    serve({
      [endpoints.search]: () => recorded("cron_search_all"),
    });
    const { unmount } = render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        {...props}
      />,
    );
    await screen.findByText("zeta");
    unmount();
  }

  test("a revisited list shows its last rows at once, then fresh ones", async () => {
    await visited();
    const fetched = held();
    show();
    // At once: the last rows, marked as updating; nothing left as placeholders.
    expect(screen.getByText("zeta")).toBeVisible();
    expect(root()).toHaveAttribute("data-refreshing");
    expect(
      screen.getByRole("progressbar", { name: "Updating" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("progressbar", { name: "Loading" })).toBeNull();
    expect(fetched.sent).toEqual([endpoints.search]);
    fetched.answer(endpoints.search, renamed(["bravo", "yankee"]));
    expect(await screen.findByText("yankee")).toBeVisible();
    expect(screen.queryByText("zeta")).toBeNull();
    expect(root()).not.toHaveAttribute("data-refreshing");
    expect(screen.queryByRole("progressbar", { name: "Updating" })).toBeNull();
  });

  test("kept rows give way to the failure", async () => {
    await visited();
    const fetched = held();
    show();
    expect(screen.getByText("zeta")).toBeVisible();
    fetched.answer(endpoints.search, new Response("", { status: 500 }));
    expect(await screen.findByRole("button", { name: "Retry" })).toBeVisible();
    expect(screen.queryByText("zeta")).toBeNull();
    expect(root()).not.toHaveAttribute("data-refreshing");
    expect(screen.queryByRole("progressbar", { name: "Updating" })).toBeNull();
  });

  test("an edit from kept rows loads the record fresh", async () => {
    await visited();
    const fetched = held();
    show();
    const row = screen.getByText("zeta").closest("tr") as HTMLElement;
    await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
    const edit = await screen.findByRole("dialog", { name: "Job" });
    const get = `${endpoints.get}00000000-0000-4000-8000-000000000002`;
    expect(fetched.sent).toContain(get);
    // Nothing to edit until the record's own answer is in.
    expect(within(edit).getByRole("progressbar")).toBeInTheDocument();
    expect(within(edit).queryByLabelText("Command")).toBeNull();
    expect(within(edit).getByRole("button", { name: "Save" })).toBeDisabled();
    fetched.answer(get, recorded("cron_get_job"));
    const command =
      await within(edit).findByLabelText<HTMLSelectElement>("Command");
    expect(command).toBeEnabled();
    expect(command.selectedOptions[0]?.text).toBe("Firmware update check");
  });

  test("a grid with `source` never shows kept data", async () => {
    await visited();
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        source={() => new Promise(() => undefined)}
      />,
    );
    expect(
      screen.getByRole("progressbar", { name: "Loading" }),
    ).toBeInTheDocument();
    expect(screen.queryByText("zeta")).toBeNull();
    expect(root()).not.toHaveAttribute("data-refreshing");
  });

  test("the page is told the kept answer once, then the fresh one", async () => {
    const told: string[][] = [];
    const onResult = (answer: { rows: Row[] }) =>
      told.push(answer.rows.map((row) => String(row.description)));
    await visited({ onResult });
    expect(told).toEqual([["alpha &amp; &lt;b&gt; job", "zeta"]]);
    told.length = 0;
    const fetched = held();
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        onResult={onResult}
      />,
    );
    await waitFor(() =>
      expect(told).toEqual([["alpha &amp; &lt;b&gt; job", "zeta"]]),
    );
    fetched.answer(endpoints.search, renamed(["bravo", "yankee"]));
    await screen.findByText("yankee");
    expect(told).toEqual([
      ["alpha &amp; &lt;b&gt; job", "zeta"],
      ["bravo", "yankee"],
    ]);
  });

  test("the page is told which answer was kept and which is fresh", async () => {
    const told: { kept: boolean }[] = [];
    const onResult = (_answer: unknown, from: { kept: boolean }) =>
      told.push(from);
    await visited({ onResult });
    expect(told).toEqual([{ kept: false }]);
    told.length = 0;
    const fetched = held();
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        onResult={onResult}
      />,
    );
    await waitFor(() => expect(told).toEqual([{ kept: true }]));
    fetched.answer(endpoints.search, renamed(["bravo", "yankee"]));
    await screen.findByText("yankee");
    expect(told).toEqual([{ kept: true }, { kept: false }]);
  });

  test("the kept answer is the one for the page's own request", async () => {
    const handler = (extra: number) => (request: object) => ({
      ...request,
      extra,
    });
    await visited({ requestHandler: handler(1) });
    held();
    const { unmount } = render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        requestHandler={handler(2)}
      />,
    );
    // Another request: nothing kept for it.
    expect(
      screen.getByRole("progressbar", { name: "Loading" }),
    ).toBeInTheDocument();
    expect(screen.queryByText("zeta")).toBeNull();
    unmount();
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        requestHandler={handler(1)}
      />,
    );
    expect(screen.getByText("zeta")).toBeVisible();
  });

  test("a search URL ending in a slash keeps its answer too", async () => {
    // As most grids' URLs do (`search_item/`, `search/`).
    const slashed = { ...endpoints, search: `${endpoints.search}/` };
    await visited({ endpoints: slashed });
    held();
    render(
      <ModelGrid grid={grid} dialog={dialog} endpoints={slashed} title="Job" />,
    );
    expect(screen.getByText("zeta")).toBeVisible();
    expect(root()).toHaveAttribute("data-refreshing");
  });

  test("a phone's cards show that they are updating", async () => {
    await visited();
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    }));
    held();
    show();
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByText("zeta")).toBeVisible();
    expect(root()).toContainElement(
      screen.getByRole("progressbar", { name: "Updating" }),
    );
  });

  test("kept rows can't be toggled, deleted or selected until fresh", async () => {
    await visited();
    const fetched = held();
    show();
    const row = () => screen.getByText("zeta").closest("tr") as HTMLElement;
    const toggle = () =>
      row().querySelector<HTMLInputElement>("[data-rowtoggle] input");
    const locked = () => [
      toggle(),
      within(row()).getByRole("button", { name: "Delete" }),
      within(row()).getByRole("checkbox", { name: "Select" }),
      screen.getByRole("checkbox", { name: "Select all" }),
    ];
    expect(toggle()).not.toBeNull();
    for (const control of locked()) expect(control).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Delete selected" }),
    ).toBeDisabled();
    // Edit and Clone load the record fresh, so they stay.
    expect(within(row()).getByRole("button", { name: "Edit" })).toBeEnabled();
    expect(within(row()).getByRole("button", { name: "Clone" })).toBeEnabled();
    fetched.answer(endpoints.search, recorded("cron_search_all"));
    await waitFor(() => expect(root()).not.toHaveAttribute("data-refreshing"));
    for (const control of locked()) expect(control).toBeEnabled();
  });

  test("a phone's kept cards can't be toggled, deleted or selected until fresh", async () => {
    await visited();
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    }));
    const fetched = held();
    show();
    const card = () =>
      screen.getByText("zeta").closest("[data-card]") as HTMLElement;
    const toggle = () =>
      card().querySelector<HTMLInputElement>("[data-rowtoggle] input");
    const selects = () => [
      within(card()).getByRole("checkbox", { name: "Select" }),
      screen.getByRole("checkbox", { name: "Select All" }),
    ];
    const deleteCommand = async () => {
      await userEvent.click(
        within(card()).getByRole("button", { name: "Actions" }),
      );
      const menu = await screen.findByRole("menu");
      const item = within(menu).getByRole("menuitem", { name: "Delete" });
      const edit = within(menu).getByRole("menuitem", { name: "Edit" });
      return { item, edit };
    };
    expect(toggle()).toBeDisabled();
    for (const control of selects()) expect(control).toBeDisabled();
    const before = await deleteCommand();
    expect(before.item).toHaveAttribute("aria-disabled", "true");
    expect(before.edit).not.toHaveAttribute("aria-disabled");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    fetched.answer(endpoints.search, recorded("cron_search_all"));
    await waitFor(() => expect(root()).not.toHaveAttribute("data-refreshing"));
    expect(toggle()).toBeEnabled();
    for (const control of selects()) expect(control).toBeEnabled();
    const after = await deleteCommand();
    expect(after.item).not.toHaveAttribute("aria-disabled");
  });
});

describe("a grid without a dialog", () => {
  test("offers no Edit beside the page's own row commands, as stock's needs get and set", async () => {
    render(
      <ModelGrid
        grid={grid}
        endpoints={{ search: endpoints.search, get: "" }}
        select={false}
        rowCommands={() => (
          <IconButton size="small" aria-label="Delete">
            x
          </IconButton>
        )}
        source={() =>
          Promise.resolve({
            rows: [{ uuid: "u1", description: "only" }],
            rowCount: 1,
            total: 1,
            current: 1,
          })
        }
      />,
    );
    const row = (await screen.findByText("only")).closest("tr");
    if (!row) throw new Error("no row");
    expect(within(row).getByRole("button", { name: "Delete" })).toBeVisible();
    expect(within(row).queryByRole("button", { name: "Edit" })).toBeNull();
    expect(row.querySelector("[data-command]")).toBeNull();
    // The parity tool's phone check tells a read-only grid by this.
    expect(document.querySelector("[data-grid]")).not.toHaveAttribute(
      "data-grid-edit",
    );
  });
});

describe("the commands' handle", () => {
  test("a grid with an edit dialog says so to the parity tool", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    await screen.findByRole("table");
    expect(document.querySelector("[data-grid]")).toHaveAttribute(
      "data-grid-edit",
    );
  });

  test("an edit column's button carries data-command too", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        editColumn="description"
      />,
    );
    const row = (await screen.findByText("zeta")).closest("tr") as HTMLElement;
    expect(within(row).getByRole("button", { name: "Edit" })).toHaveAttribute(
      "data-command",
      "edit",
    );
  });

  test("a row's edit icon carries data-command on the desktop", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    await screen.findByRole("table");
    const edit = document.querySelector('tbody [data-command="edit"]');
    expect(edit).not.toBeNull();
    expect(edit?.getAttribute("aria-label")).toBe("Edit");
  });
});

describe("on a phone", () => {
  // Below MUI's `sm` breakpoint: `(min-width:600px)` doesn't match.
  beforeEach(() => {
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    }));
  });

  const cardOf = (element: HTMLElement) => {
    const card = element.closest<HTMLElement>("[data-card]");
    if (!card) throw new Error("no card");
    return card;
  };

  test("on a phone each row is a card", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const zeta = await screen.findByText("zeta");
    expect(zeta).toBeVisible();
    expect(screen.getByText("alpha & <b> job")).toBeVisible();
    expect(screen.queryByRole("table")).toBeNull();
    expect(
      within(cardOf(zeta)).getByText(
        "Firmware update check · 30 · 1 · * · * · *",
      ),
    ).toBeVisible();
  });

  test("the grid and each card carry the markers the parity tool reads", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const zeta = await screen.findByText("zeta");
    expect(document.querySelectorAll("[data-grid]")).toHaveLength(1);
    expect(cardOf(zeta).hasAttribute("data-card")).toBe(true);
    expect(document.querySelector("[data-grid]")).toContainElement(
      cardOf(zeta),
    );
  });

  test("a card's Edit menu item carries data-command", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const card = cardOf(await screen.findByText("zeta"));
    await userEvent.click(
      within(card).getByRole("button", { name: "Actions" }),
    );
    const menu = await screen.findByRole("menu");
    expect(
      [...menu.querySelectorAll("[data-command]")].map((item) =>
        item.getAttribute("data-command"),
      ),
    ).toEqual(["edit", "copy", "delete"]);
  });

  test("a card's Actions menu has the row's commands", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const card = cardOf(await screen.findByText("zeta"));
    await userEvent.click(
      within(card).getByRole("button", { name: "Actions" }),
    );
    const menu = await screen.findByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(["Edit", "Clone", "Delete"]);
  });

  test("a card's Delete asks first, then deletes the row", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.del]: () => recorded("cron_del"),
    });
    show();
    const card = cardOf(await screen.findByText("zeta"));
    await userEvent.click(
      within(card).getByRole("button", { name: "Actions" }),
    );
    await userEvent.click(
      await screen.findByRole("menuitem", { name: "Delete" }),
    );
    const confirm = await screen.findByRole("dialog");
    expect(within(confirm).getByText("Remove selected item(s)?")).toBeVisible();
    await userEvent.click(
      within(confirm).getByRole("button", { name: "Delete" }),
    );
    await waitFor(() =>
      expect(sent.map(({ url }) => url)).toContain(
        `${endpoints.del}00000000-0000-4000-8000-000000000002`,
      ),
    );
  });

  test("Select All in the phone's toolbar selects every row on the page", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    await screen.findByText("zeta");
    expect(
      screen.getByRole("button", { name: "Delete selected" }),
    ).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: "Select All" }));
    const rows = screen.getAllByRole("checkbox", { name: "Select" });
    expect(rows.length).toBeGreaterThan(1);
    for (const row of rows) expect(row).toBeChecked();
    expect(
      screen.getByRole("button", { name: "Delete selected" }),
    ).toBeEnabled();
    await userEvent.click(screen.getByRole("checkbox", { name: "Select All" }));
    for (const row of rows) expect(row).not.toBeChecked();
  });

  test("tapping a card opens its editor", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job"),
    });
    show();
    await userEvent.click(await screen.findByText("zeta"));
    const edit = await screen.findByRole("dialog", { name: "Job" });
    expect(await within(edit).findByLabelText("Hours")).toHaveValue("1");
    expect(sent.at(-1)?.url).toBe(
      `${endpoints.get}00000000-0000-4000-8000-000000000002`,
    );
  });

  test("Add is a button in the grid, one per grid on a page with several", async () => {
    const other = { ...endpoints, get: "/api/cron/settings/get_other/" };
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job_new"),
      [other.get]: () => recorded("cron_get_job_new"),
    });
    render(
      <>
        <section aria-label="Jobs">
          <ModelGrid
            grid={grid}
            dialog={dialog}
            endpoints={endpoints}
            title="Job"
          />
        </section>
        <section aria-label="Others">
          <ModelGrid
            grid={grid}
            dialog={dialog}
            endpoints={other}
            title="Other"
          />
        </section>
      </>,
    );
    const jobs = screen.getByRole("region", { name: "Jobs" });
    const others = screen.getByRole("region", { name: "Others" });
    await within(jobs).findByText("zeta");
    await within(others).findByText("zeta");
    const add = within(jobs).getByRole("button", { name: "Add" });
    expect(add).not.toHaveClass("MuiFab-root");
    expect(add).toHaveClass("MuiButton-contained");
    expect(screen.getAllByRole("button", { name: "Add" })).toHaveLength(2);

    await userEvent.click(add);
    await screen.findByRole("dialog", { name: "Job" });
    expect(sent.at(-1)?.url).toBe(endpoints.get);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await userEvent.click(within(others).getByRole("button", { name: "Add" }));
    await screen.findByRole("dialog", { name: "Other" });
    expect(sent.at(-1)?.url).toBe(other.get);
  });

  test("a long unbroken value stays inside the card", async () => {
    const description = "x".repeat(200);
    const address = "2001:0db8:85a3:0000:0000:8a2e:0370:7334";
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        source={() =>
          Promise.resolve({
            rows: [{ uuid: "u1", enabled: "1", description, command: address }],
            rowCount: 1,
            total: 1,
            current: 1,
          })
        }
      />,
    );
    const title = await screen.findByText(description);
    const rest = screen.getByText(address);
    expect(title).toHaveStyle({ overflowWrap: "anywhere" });
    expect(rest).toHaveStyle({ overflowWrap: "anywhere" });
    expect(cardOf(title)).toHaveStyle({ minWidth: "0" });
  });

  test("a page's own toolbar row wraps, and its selects shrink to the screen", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        actions={
          <Stack direction="row" spacing={1} data-testid="filters">
            <FormControl size="small" sx={{ width: 200 }}>
              <InputLabel htmlFor="severity">Severity</InputLabel>
              <NativeSelect inputProps={{ id: "severity" }}>
                <option value="a">a</option>
              </NativeSelect>
            </FormControl>
          </Stack>
        }
      />,
    );
    await screen.findByText("zeta");
    const filters = screen.getByTestId("filters");
    expect(filters).toHaveStyle({ flexWrap: "wrap" });
    expect(filters.parentElement).toHaveStyle({ flexWrap: "wrap" });
    const control = screen
      .getByLabelText("Severity")
      .closest<HTMLElement>(".MuiFormControl-root");
    expect(control).toHaveStyle({ minWidth: "0", maxWidth: "100%" });
  });

  test("a group's header carries the marker the parity tool reads", async () => {
    render(
      <ModelGrid
        grid={grid}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
        groupRow={(row) =>
          row.uuid === "bucket" ? "Automatically generated rules" : undefined
        }
        source={() =>
          Promise.resolve({
            rows: [{ uuid: "bucket" }],
            rowCount: 1,
            total: 1,
            current: 1,
          })
        }
      />,
    );
    const header = await screen.findByText("Automatically generated rules");
    expect(header.closest("[data-card-group]")).not.toBeNull();
    expect(document.querySelector("[data-card]")).toBeNull();
  });

  test("the row toggle still works in a card", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.toggle]: () => recorded("cron_toggle"),
    });
    show();
    const card = cardOf(await screen.findByText("zeta"));
    const toggle = within(card).getByRole("checkbox", { name: "Enabled" });
    expect(toggle.closest("[data-rowtoggle]")).not.toBeNull();
    await userEvent.click(toggle);
    await waitFor(() =>
      expect(sent.map(({ url }) => url)).toContain(
        `${endpoints.toggle}00000000-0000-4000-8000-000000000002`,
      ),
    );
    // The toggle is not a tap on the card: no editor.
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  test("on a phone the sortable columns are chips", async () => {
    const sent = serve({
      [endpoints.search]: () => recorded("cron_search_all"),
    });
    const unsortable: FormGrid = {
      ...grid,
      fields: grid.fields.map((column) =>
        column["column-id"] === "minutes"
          ? { ...column, sortable: "false" }
          : column,
      ),
    };
    render(
      <ModelGrid
        grid={unsortable}
        dialog={dialog}
        endpoints={endpoints}
        title="Job"
      />,
    );
    await screen.findByText("zeta");
    const chips = () => [
      ...document.querySelectorAll<HTMLElement>("[data-sort-chip]"),
    ];
    const chip = (label: string) => {
      const found = chips().find((each) => each.textContent === label);
      if (!found) throw new Error(`no chip ${label}`);
      return found;
    };
    // The visible columns the desktop header can sort by, in its order: not Minutes, which
    // isn't sortable, nor the hidden ID and Parameters.
    expect(chips().map((each) => each.textContent)).toEqual([
      "Enabled",
      "Description",
      "Command",
      "Hours",
      "Day of the month",
      "Months",
      "Days of the week",
    ]);
    expect(chips().every((each) => each.closest("[data-grid]"))).toBe(true);
    expect(
      chips().every((each) => each.getAttribute("aria-pressed") === "false"),
    ).toBe(true);
    await userEvent.click(chip("Description"));
    await waitFor(() =>
      expect(searches(sent).at(-1)).toBe(
        '{"current":1,"rowCount":50,"sort":{"description":"asc"}}',
      ),
    );
    expect(chip("Description")).toHaveAttribute("aria-pressed", "true");
    expect(chip("Description")).toHaveClass("MuiChip-filled");
    expect(
      chip("Description").querySelector('[data-testid="ArrowUpwardIcon"]'),
    ).not.toBeNull();
    expect(chip("Command")).toHaveAttribute("aria-pressed", "false");
    expect(chip("Command")).toHaveClass("MuiChip-outlined");
    // A full touch target, as the theme makes buttons below `sm`.
    expect(
      chips().every((each) => getComputedStyle(each).height === "44px"),
    ).toBe(true);
    await userEvent.click(chip("Description"));
    await waitFor(() =>
      expect(searches(sent).at(-1)).toBe(
        '{"current":1,"rowCount":50,"sort":{"description":"desc"}}',
      ),
    );
    expect(
      chip("Description").querySelector('[data-testid="ArrowDownwardIcon"]'),
    ).not.toBeNull();
  });

  test("on a phone the pagination wraps to the screen rather than running past it", async () => {
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    await screen.findByText("zeta");
    const toolbar = document.querySelector<HTMLElement>(
      ".MuiTablePagination-toolbar",
    );
    expect(toolbar).toHaveStyle({ flexWrap: "wrap" });
    // The spacer's `flex: 1 1 100%` would take a whole line of its own once it wraps.
    expect(document.querySelector(".MuiTablePagination-spacer")).toHaveStyle({
      display: "none",
    });
    // Every control is still there: the page size and both page buttons.
    expect(within(toolbar as HTMLElement).getByRole("combobox")).toBeVisible();
    expect(
      within(toolbar as HTMLElement).getByRole("button", {
        name: /next page/i,
      }),
    ).toBeVisible();
  });
});

describe("the header row", () => {
  /** A ResizeObserver that never reports, and the table's box `scrollWidth` wide in a box
   * 800 px wide; what it was told to watch, and whether it was disconnected. */
  function measured(scrollWidth: () => number) {
    const watching = { observed: 0, disconnected: 0 };
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {
          watching.observed += 1;
        }
        unobserve() {
          return undefined;
        }
        disconnect() {
          watching.disconnected += 1;
        }
      },
    );
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(
      scrollWidth,
    );
    vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(800);
    return watching;
  }

  const headerCell = async () => {
    const table = await screen.findByRole("table");
    await within(table).findByText("zeta");
    return within(table).getByRole("columnheader", { name: "Description" });
  };

  test("the header stays in view when the grid fits", async () => {
    const watching = measured(() => 800);
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    // The shell's app bar Toolbar, as Shell.tsx draws it, beside the grid.
    const { unmount } = render(
      <Themed>
        <Toolbar data-testid="bar" sx={{ minHeight: APPBAR_HEIGHT }} />
        <ModelGrid
          grid={grid}
          dialog={dialog}
          endpoints={endpoints}
          title="Job"
        />
      </Themed>,
    );
    const th = await headerCell();
    // Just under the bar: jsdom's 1024 px window is past `sm`, where the toolbar mixin
    // makes the bar 64 px high.
    const bar = getComputedStyle(screen.getByTestId("bar")).minHeight;
    expect(bar).toBe("64px");
    expect(th).toHaveStyle({ position: "sticky", top: bar });
    expect(screen.getByRole("table").parentElement).toHaveStyle({
      overflowX: "visible",
    });
    expect(watching.observed).toBeGreaterThan(0);
    unmount();
    expect(watching.disconnected).toBeGreaterThan(0);
  });

  test("a grid wider than its box scrolls and its header doesn't stick", async () => {
    measured(() => 1200);
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const th = await headerCell();
    expect(screen.getByRole("table").parentElement).toHaveStyle({
      overflowX: "auto",
    });
    expect(th).not.toHaveStyle({ position: "sticky" });
  });

  test("new rows that widen the grid are measured again", async () => {
    let width = 800;
    measured(() => width);
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const th = await headerCell();
    expect(th).toHaveStyle({ position: "sticky" });
    // The next answer's rows are wider; the stub observer reports nothing.
    width = 1200;
    await userEvent.click(screen.getByRole("button", { name: "Description" }));
    await waitFor(() =>
      expect(screen.getByRole("table").parentElement).toHaveStyle({
        overflowX: "auto",
      }),
    );
    expect(
      screen.getByRole("columnheader", { name: "Description" }),
    ).not.toHaveStyle({ position: "sticky" });
  });

  test("without a ResizeObserver the grid scrolls sideways as before", async () => {
    vi.stubGlobal("ResizeObserver", undefined);
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    const th = await headerCell();
    expect(screen.getByRole("table").parentElement).toHaveStyle({
      overflowX: "auto",
    });
    expect(th).not.toHaveStyle({ position: "sticky" });
  });

  test("a maximized grid's header sticks to the top of its dialog, which has no app bar", async () => {
    measured(() => 800);
    serve({ [endpoints.search]: () => recorded("cron_search_all") });
    show();
    await headerCell();
    await userEvent.click(
      screen.getByRole("button", { name: "Maximize grid" }),
    );
    const maximized = await screen.findByRole("dialog");
    await within(maximized).findByText("zeta");
    expect(
      within(maximized).getByRole("columnheader", { name: "Description" }),
    ).toHaveStyle({ position: "sticky", top: "0px" });
  });
});

describe("child rows", () => {
  const hostDialog = recordedForm(
    "OPNsense/Unbound/dialogHostOverride",
  ) as FormDefinition;
  const hostGrid = recordedForm(
    "OPNsense/Unbound/dialogHostOverride",
    "grid",
  ) as FormGrid;
  const aliasDialog = recordedForm(
    "OPNsense/Unbound/dialogHostAlias",
  ) as FormDefinition;
  const hosts = {
    search: "/api/unbound/settings/search_host_override",
    get: "/api/unbound/settings/get_host_override/",
    toggle: "/api/unbound/settings/toggle_host_override/",
  };
  const aliases = {
    search: "/api/unbound/settings/search_host_alias",
    get: "/api/unbound/settings/get_host_alias/",
    toggle: "/api/unbound/settings/toggle_host_alias/",
  };

  function showHosts(withChildren: boolean) {
    render(
      <ModelGrid
        grid={hostGrid}
        dialog={hostDialog}
        endpoints={hosts}
        select={false}
        childRows={
          withChildren
            ? (row) => (row._children as Row[] | undefined) ?? []
            : undefined
        }
        override={(row) =>
          row.isAlias
            ? { endpoints: aliases, dialog: aliasDialog, title: "Edit alias" }
            : undefined
        }
      />,
    );
  }

  test("a row without children draws nothing extra", async () => {
    serve({ [hosts.search]: () => recorded("unbound_settings_host_search") });
    showHosts(true);
    await screen.findByText("lab-mx");
    // lab-a has two aliases; lab-mx, lab-off and the wildcard none.
    expect(screen.getAllByRole("button", { name: "Expand" })).toHaveLength(1);
    expect(screen.queryByText("alias-a")).toBeNull();
  });

  test("without `children` a grid draws no expand control", async () => {
    serve({ [hosts.search]: () => recorded("unbound_settings_host_search") });
    showHosts(false);
    await screen.findByText("lab-mx");
    expect(screen.queryByRole("button", { name: "Expand" })).toBeNull();
  });

  test("an open row shows its children, which toggle through their own endpoint", async () => {
    const sent = serve({
      [hosts.search]: () => recorded("unbound_settings_host_search"),
      [aliases.toggle]: () => new Response('{"result":"Disabled"}'),
    });
    showHosts(true);
    await userEvent.click(
      await screen.findByRole("button", { name: "Expand" }),
    );
    const alias = (await screen.findByText("alias-a")).closest("tr");
    if (!alias) throw new Error("no alias row");
    await userEvent.click(within(alias).getByRole("checkbox"));
    await waitFor(() =>
      expect(sent.some(({ url }) => url.startsWith(aliases.toggle))).toBe(true),
    );
    await userEvent.click(screen.getByRole("button", { name: "Collapse" }));
    expect(screen.queryByText("alias-a")).toBeNull();
  });
});

describe("the width crossing sm", () => {
  /** `matchMedia` answering `(min-width:Npx)` queries for a viewport of `width`. */
  function viewport(width: number) {
    vi.stubGlobal("matchMedia", (query: string) => {
      const min = /min-width:\s*([\d.]+)px/.exec(query);
      return {
        matches: min ? width >= Number(min[1]) : false,
        media: query,
        onchange: null,
        addListener: () => undefined,
        removeListener: () => undefined,
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
        dispatchEvent: () => false,
      };
    });
  }

  const jobs = () => (
    <ModelGrid grid={grid} dialog={dialog} endpoints={endpoints} title="Job" />
  );

  async function typeIntoEdit() {
    const row = (await screen.findByText("zeta")).closest("tr") as HTMLElement;
    await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
    const edit = await screen.findByRole("dialog", { name: "Job" });
    const hours = await within(edit).findByLabelText("Hours");
    await userEvent.clear(hours);
    await userEvent.type(hours, "23");
  }

  test("an open edit dialog keeps what was typed when the width crosses sm", async () => {
    viewport(1440);
    serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job"),
    });
    const { rerender } = render(jobs());
    await typeIntoEdit();
    viewport(390);
    rerender(jobs());
    expect(
      within(screen.getByRole("dialog", { name: "Job" })).getByLabelText(
        "Hours",
      ),
    ).toHaveValue("23");
  });

  test("a maximized grid's open edit dialog keeps what was typed when the width crosses sm", async () => {
    viewport(1440);
    serve({
      [endpoints.search]: () => recorded("cron_search_all"),
      [endpoints.get]: () => recorded("cron_get_job"),
    });
    const { rerender } = render(jobs());
    await userEvent.click(
      await screen.findByRole("button", { name: "Maximize grid" }),
    );
    await typeIntoEdit();
    viewport(390);
    rerender(jobs());
    expect(
      within(screen.getByRole("dialog", { name: "Job" })).getByLabelText(
        "Hours",
      ),
    ).toHaveValue("23");
  });
});

describe("a boolean column", () => {
  const flags: FormGrid = {
    edit_dialog_id: "",
    table_id: "",
    fields: [
      {
        "column-id": "name",
        label: "Name",
        type: "string",
        visible: "true",
        sortable: "true",
        identifier: "true",
      },
      {
        "column-id": "flag",
        label: "Flag",
        type: "string",
        visible: "true",
        sortable: "true",
        identifier: "false",
        formatter: "boolean",
      },
    ],
  };

  test("an off value's cross is drawn in the theme's text.disabled, which reads on paper", async () => {
    render(
      <Themed>
        <ModelGrid
          grid={flags}
          endpoints={{ search: "", get: "" }}
          source={() =>
            Promise.resolve({
              rows: [{ name: "off", flag: "0" }],
              rowCount: 1,
              total: 1,
              current: 1,
            })
          }
        />
      </Themed>,
    );
    await screen.findByText("off");
    const cross = document.querySelector('svg[data-value="0"]');
    if (!cross) throw new Error("no cross");
    // The light scheme's, as jsdom matches no `prefers-color-scheme: dark`; theme.test.tsx
    // checks text.disabled reaches 3:1 on paper in both schemes.
    expect(getComputedStyle(cross).color).toBe(
      hexToRgb(theme.palette.text.disabled),
    );
  });
});

describe("a statusled column", () => {
  const leds: FormGrid = {
    edit_dialog_id: "",
    table_id: "",
    fields: [
      {
        "column-id": "name",
        label: "Name",
        type: "string",
        visible: "true",
        sortable: "true",
        identifier: "true",
      },
      {
        "column-id": "led",
        label: "Led",
        type: "string",
        visible: "true",
        sortable: "true",
        identifier: "false",
        formatter: "statusled",
      },
    ],
  };

  test("a muted status square reads at 3:1", async () => {
    render(
      <Themed>
        <ModelGrid
          grid={leds}
          endpoints={{ search: "", get: "" }}
          source={() =>
            Promise.resolve({
              rows: [{ name: "idle", led: "grey" }],
              rowCount: 1,
              total: 1,
              current: 1,
            })
          }
        />
      </Themed>,
    );
    await screen.findByText("idle");
    const square = document.querySelector('svg[data-value="muted"]');
    if (!square) throw new Error("no square");
    expect(square).not.toHaveClass("MuiSvgIcon-colorDisabled");
    // The light scheme's, as jsdom matches no `prefers-color-scheme: dark`.
    expect(getComputedStyle(square).color).toBe(
      hexToRgb(theme.palette.text.disabled),
    );
  });
});
