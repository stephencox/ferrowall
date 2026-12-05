import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { posted, serveRecorded } from "../../test/serve";
import { DhcrelayRelay } from "./relay";

const RECORDED = {
  "/api/dhcrelay/settings/search_relay": "dhcrelay_settings_search_relay",
  "/api/dhcrelay/settings/search_dest": "dhcrelay_settings_search_dest",
};

test("each relay shows its status as the stock statusled square, after Enabled", async () => {
  serveRecorded(RECORDED);
  render(<DhcrelayRelay />);
  const relays = (await screen.findByText("LABRELAY")).closest("table");
  if (!relays) throw new Error("no relays table");
  const headings = within(relays)
    .getAllByRole("columnheader")
    .map((cell) => cell.textContent);
  expect(headings.indexOf("Status")).toBe(headings.indexOf("Enabled") + 1);
  const square = (text: string) =>
    within(screen.getByText(text).closest("tr") as HTMLElement)
      .getByTestId("SquareIcon")
      .getAttribute("data-value");
  expect(square("LABRELAY")).toBe("green");
  expect(square("LABDHCP")).toBe("muted");
});

test("Apply reconfigures the relay and searches the relays again", async () => {
  const sent = serveRecorded(RECORDED, {
    "/api/dhcrelay/service/reconfigure": () => '{"status":"ok"}',
  });
  render(<DhcrelayRelay />);
  await screen.findByText("LABRELAY");
  const searches = () =>
    posted(sent, "/api/dhcrelay/settings/search_relay").length;
  const before = searches();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, "/api/dhcrelay/service/reconfigure")).toHaveLength(1),
  );
  await waitFor(() => expect(searches()).toBeGreaterThan(before));
});
