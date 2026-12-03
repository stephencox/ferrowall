import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { byteFormat } from "../../grid/ModelGrid";
import { stubFetch, type Sent } from "../../test/recorded";
import { DiagnosticsFwPftop } from "./fw_pftop";
import { DiagnosticsFwStates } from "./fw_states";

const API = "/api/diagnostics/firewall/";

const STATE = {
  id: "0000000000000001/abcdef01",
  label: "02f4bab031b57d1e30553ce08e0ec131",
  descr: "Default allow LAN to any rule",
  iface: "vtnet0",
  interface: "LAN",
  direction: "in",
  proto: "tcp",
  src_addr: "10.0.2.2",
  src_port: "54170",
  dst_addr: "2001:db8::1",
  dst_port: "22",
  nat_addr: "",
  gateway: "",
  state: "ESTABLISHED:ESTABLISHED",
};

function serve() {
  return stubFetch(({ url, method }) => {
    const path = url.replace(/\/$/, "");
    const json = (value: unknown) =>
      new Response(JSON.stringify(value), { status: 200 });
    if (path === `${API}list_rule_ids`)
      return json({ items: [{ id: STATE.label, descr: STATE.descr }] });
    if (path === `${API}query_states` && method === "POST")
      return json({ rows: [STATE], rowCount: 1, total: 1, current: 1 });
    if (path === `${API}query_pf_top` && method === "POST")
      return json({
        rows: [
          {
            ...STATE,
            dir: "out",
            gw_addr: null,
            age: "12",
            expire: "86400",
            pkts: "40",
            bytes: "1536",
            avg: "0",
          },
        ],
        rowCount: 1,
        total: 1,
        current: 1,
      });
    if (path.startsWith(`${API}del_state/`)) return json({ result: "" });
    if (path === `${API}kill_states`)
      return json({ result: "ok", dropped_states: 1 });
    if (path === `${API}flush_states`) return json({ result: "ok" });
    if (path === `${API}flush_sources`) return json({ result: "ok" });
    return new Response("", { status: 404 });
  });
}

const posts = (sent: Sent[], url: string) =>
  sent
    .filter(
      (request) =>
        request.url.replace(/\/$/, "") === url && request.method === "POST",
    )
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

test("the states page searches by rule, drops a state and kills the matches", async () => {
  const sent = serve();
  render(<DiagnosticsFwStates />);
  const row = (await screen.findByText("10.0.2.2:54170")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText("2001:db8::1:[22]")).toBeVisible();
  expect(within(row).getByTitle("in")).toBeInTheDocument();
  expect(within(row).getByRole("link", { name: STATE.descr })).toHaveAttribute(
    "href",
    `/ui/diagnostics/firewall/rule_lookup?rid=${STATE.label}`,
  );
  await userEvent.click(within(row).getByRole("button", { name: "Drop" }));
  const remove = await screen.findByRole("dialog", { name: "Remove" });
  expect(posts(sent, `${API}del_state/${STATE.id}`)).toHaveLength(0);
  await userEvent.click(within(remove).getByRole("button", { name: "Delete" }));
  await waitFor(() =>
    expect(posts(sent, `${API}del_state/${STATE.id}`)).toHaveLength(1),
  );

  // Killing is offered once a rule (or a phrase) narrows the states.
  expect(
    screen.queryByRole("button", { name: "kill all matched states" }),
  ).toBeNull();
  await userEvent.selectOptions(
    screen.getByLabelText("Select rule"),
    STATE.label,
  );
  await waitFor(() =>
    expect(posts(sent, `${API}query_states`).at(-1)).toMatchObject({
      ruleid: STATE.label,
    }),
  );
  await userEvent.click(
    await screen.findByRole("button", { name: "kill all matched states" }),
  );
  const ask = await screen.findByRole("dialog", {
    name: "Delete all filtered states",
  });
  await userEvent.click(within(ask).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posts(sent, `${API}kill_states`)).toEqual([
      { filter: "", ruleid: STATE.label },
    ]),
  );
});

test("the states page's actions reset the tables after asking", async () => {
  const sent = serve();
  render(<DiagnosticsFwStates />);
  await userEvent.click(await screen.findByRole("tab", { name: "Actions" }));
  await userEvent.click(
    screen.getByRole("button", { name: "Reset state table" }),
  );
  const ask = await screen.findByRole("dialog", { name: "Reset state table" });
  expect(
    within(ask).getByText(/all open connections will be broken/),
  ).toBeVisible();
  await userEvent.click(within(ask).getByRole("button", { name: "Reset" }));
  await waitFor(() =>
    expect(posts(sent, `${API}flush_states`)).toHaveLength(1),
  );
  expect(posts(sent, `${API}flush_sources`)).toHaveLength(0);
});

test("the sessions page sorts and shows sizes as the stock grid does", async () => {
  const sent = serve();
  render(<DiagnosticsFwPftop />);
  const row = (await screen.findByText("10.0.2.2:54170")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText("1.50 KB")).toBeVisible();
  expect(within(row).getByTitle("out")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Proto" }));
  await waitFor(() =>
    expect(posts(sent, `${API}query_pf_top`).at(-1)).toMatchObject({
      sort: { proto: "asc" },
    }),
  );
  expect(byteFormat(1000, 2)).toBe("1000 Bytes");
});
