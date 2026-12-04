import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { UnboundDnsbl } from "./dnsbl";
import { posted, serveUnbound } from "./testing";

test("the blocklist page's Apply posts service/dnsbl", async () => {
  const sent = serveUnbound({
    "/api/unbound/service/dnsbl": () => '{"status":"OK\\n\\n"}',
  });
  render(<UnboundDnsbl />);
  const table = await screen.findByRole("table");
  await within(table).findByText("lab_policy");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, "/api/unbound/service/dnsbl")).toHaveLength(1),
  );
});

test("the Tester shows the blocklist's answer as JSON", async () => {
  serveUnbound({
    "/api/unbound/diagnostics/testBlocklist": () =>
      '{"action":"block","policy":"lab_policy"}',
  });
  render(<UnboundDnsbl tab="blocklist_tester" />);
  await userEvent.type(
    await screen.findByLabelText("Domain"),
    "blocked.lab.internal",
  );
  await userEvent.click(screen.getByRole("button", { name: "Test" }));
  expect(await screen.findByText(/"action": "block"/)).toBeVisible();
});
