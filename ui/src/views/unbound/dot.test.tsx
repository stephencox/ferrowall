import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { UnboundDnsOverTls, UnboundForward } from "./dot";
import { posted, serveUnbound } from "./testing";

test("the DoT page lists the DoT servers and adds through addDot", async () => {
  const sent = serveUnbound({
    "/api/unbound/settings/addDot": () => '{"result":"saved","uuid":"x"}',
  });
  render(<UnboundDnsOverTls />);
  const table = await screen.findByRole("table");
  await within(table).findByText("198.51.100.53");
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(
    within(dialog).getByLabelText("Server IP"),
    "198.51.100.60",
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(posted(sent, "/api/unbound/settings/addDot")).toHaveLength(1),
  );
});

test("Query Forwarding searches the forwards", async () => {
  const sent = serveUnbound();
  render(<UnboundForward />);
  const table = await screen.findByRole("table");
  await within(table).findByText("lab.forward");
  expect(posted(sent, "/api/unbound/settings/searchForward")).toHaveLength(1);
  expect(posted(sent, "/api/unbound/settings/searchDot")).toHaveLength(0);
});
