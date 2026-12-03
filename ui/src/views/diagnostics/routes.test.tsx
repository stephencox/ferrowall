import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { diagnosticsAnswer, stubFetch } from "../../test/recorded";
import { DiagnosticsRoutes } from "./routes";

function serve(removed = "found") {
  return stubFetch(({ url }) => {
    if (url.startsWith("/api/diagnostics/interface/get_routes/"))
      return new Response(
        JSON.stringify(diagnosticsAnswer("getRoutesAction")),
        {
          status: 200,
        },
      );
    if (url === "/api/diagnostics/interface/del_route/")
      return new Response(JSON.stringify({ message: removed }), {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
}

test("the routes page lists and deletes", async () => {
  const sent = serve();
  render(<DiagnosticsRoutes />);
  expect(await screen.findByText("10.0.2.0/24")).toBeVisible();
  expect(screen.getAllByText("Loopback").length).toBeGreaterThan(0);
  expect(sent[0]?.url).toBe("/api/diagnostics/interface/get_routes/?resolve=");
  const row = screen.getByText("10.0.2.0/24").closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  const ask = await screen.findByRole("dialog", {
    name: "Remove static route (ipv4,10.0.2.0/24,link#1)",
  });
  expect(ask).toHaveTextContent(
    "Are you sure you want to remove this route? Proceeding may lead to loss of connectivity.",
  );
  await userEvent.click(within(ask).getByRole("button", { name: "Yes" }));
  await waitFor(() => {
    const deleted = sent.find(
      ({ url }) => url === "/api/diagnostics/interface/del_route/",
    );
    expect(deleted?.method).toBe("POST");
    expect(JSON.parse(deleted?.body ?? "{}")).toEqual({
      family: "ipv4",
      destination: "10.0.2.0/24",
      gateway: "link#1",
    });
  });
  // The table is read again after the delete, and with names when asked.
  await waitFor(() =>
    expect(sent.filter(({ method }) => method === "GET")).toHaveLength(2),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await userEvent.click(screen.getByLabelText("Name resolution"));
  await userEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() =>
    expect(sent.map(({ url }) => url)).toContain(
      "/api/diagnostics/interface/get_routes/?resolve=yes",
    ),
  );
});

test("a route the kernel didn't remove is reported and the table kept", async () => {
  const sent = serve("not_found");
  render(<DiagnosticsRoutes />);
  const row = (await screen.findByText("10.0.2.0/24")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  const ask = await screen.findByRole("dialog");
  await userEvent.click(within(ask).getByRole("button", { name: "Yes" }));
  const failed = await screen.findByRole("dialog", {
    name: "Route removal failed",
  });
  expect(failed).toHaveTextContent(
    "The route was either not found or the kernel refused to delete it.",
  );
  expect(sent.filter(({ method }) => method === "GET")).toHaveLength(1);
  await userEvent.click(within(failed).getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});
