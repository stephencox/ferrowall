import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { DiagnosticsDnsDiagnostics } from "./dns_diagnostics";
import { DiagnosticsPortprobe } from "./portprobe";
import { DiagnosticsTraceroute } from "./traceroute";

/** The page's form, `get` and `set` answered from the throwaway's recordings; `set` with
 * the refusal first when `refused` is given. */
function stub(form: string, api: string, model: string, refused?: string) {
  let sets = 0;
  return stubFetch(({ url }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === `/ferrowall/forms/OPNsense/Diagnostics/${form}`)
      return ok(JSON.stringify(recordedForm(`OPNsense/Diagnostics/${form}`)));
    if (url === `${api}get`)
      return ok(recording(`diagnostics_tools_${model}_get`).body);
    if (url === `${api}set`) {
      sets += 1;
      const name = refused && sets === 1 ? refused : "set";
      return ok(recording(`diagnostics_tools_${model}_${name}`).body);
    }
    return new Response("", { status: 404 });
  });
}

test("dns lookup shows each record type's answers", async () => {
  const sent = stub(
    "dns_diagnostics",
    "/api/diagnostics/dns_diagnostics/",
    "dns",
  );
  render(<DiagnosticsDnsDiagnostics />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  const row = (await screen.findByText("AAAA")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText(/::1/)).toBeVisible();
  expect(sent.filter(({ method }) => method === "POST")).toHaveLength(1);
});

test("a refused host shows the model's message and no response", async () => {
  stub("portprobe", "/api/diagnostics/portprobe/", "portprobe", "set_shell");
  render(<DiagnosticsPortprobe />);
  await userEvent.click(await screen.findByRole("button", { name: "Apply" }));
  expect(
    await screen.findByText("Provide a valid hostname or address."),
  ).toBeVisible();
  expect(screen.queryByText("Response")).toBeNull();
  // Asked again, the probe answers.
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(
    await screen.findByText(/Connection to 127.0.0.1 22 port/),
  ).toBeVisible();
});

test("trace route lists the hops under the notice", async () => {
  stub("traceroute", "/api/diagnostics/traceroute/", "traceroute");
  render(<DiagnosticsTraceroute />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  expect(await screen.findByText("(127.0.0.1)")).toBeVisible();
  expect(screen.getByText(/whois.radb.net/)).toBeVisible();
});

test("on a phone the dns answers are cards", async () => {
  phone();
  stub("dns_diagnostics", "/api/diagnostics/dns_diagnostics/", "dns");
  render(<DiagnosticsDnsDiagnostics />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  await screen.findByText("AAAA");
  const [list] = grids();
  expect(list?.querySelector("table")).toBeNull();
  const cards = cardsOf(list);
  expect(cards).toHaveLength(2);
  expect(cards[1]?.textContent).toContain("::1");
  expect(cards[1]?.textContent).toContain("127.0.0.1");
});

test("on a phone the trace route hops are cards", async () => {
  phone();
  stub("traceroute", "/api/diagnostics/traceroute/", "traceroute");
  render(<DiagnosticsTraceroute />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  await screen.findByText(/0\.012 ms/);
  const [list] = grids();
  expect(list?.querySelector("table")).toBeNull();
  expect(cardsOf(list)).toHaveLength(1);
  // The notice is above the cards, not lost with the table's head.
  expect(screen.getByText(/whois.radb.net/)).toBeVisible();
});

/** The Paper that holds the results' list. */
function resultsPaper() {
  const paper = grids()[0]?.closest(".MuiPaper-root");
  if (!paper) throw new Error("no results paper");
  return paper;
}

test("the results' outline is a desktop's: a phone's cards have none", async () => {
  stub("traceroute", "/api/diagnostics/traceroute/", "traceroute");
  const desktop = render(<DiagnosticsTraceroute />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  await screen.findByText("(127.0.0.1)");
  expect(resultsPaper()).toHaveClass("MuiPaper-outlined");
  desktop.unmount();

  phone();
  stub("traceroute", "/api/diagnostics/traceroute/", "traceroute");
  render(<DiagnosticsTraceroute />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  await screen.findByText(/0\.012 ms/);
  expect(resultsPaper()).not.toHaveClass("MuiPaper-outlined");
});

test("the dns answers' outline is a desktop's too", async () => {
  phone();
  stub("dns_diagnostics", "/api/diagnostics/dns_diagnostics/", "dns");
  render(<DiagnosticsDnsDiagnostics />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  await screen.findByText("AAAA");
  expect(resultsPaper()).not.toHaveClass("MuiPaper-outlined");
});
