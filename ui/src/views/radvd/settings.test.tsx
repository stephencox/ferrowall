import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { posted, serveRecorded } from "../../test/serve";
import { RadvdSettings } from "./settings";

test("Apply posts radvd's reconfigure and refreshes the service widget", async () => {
  const sent = serveRecorded(
    {
      "/api/radvd/settings/search_entry": "radvd_settings_search",
      "/api/radvd/service/status": "radvd_service_status",
    },
    { "/api/radvd/service/reconfigure": () => '{"status":"ok"}' },
  );
  render(<RadvdSettings />);
  expect(await screen.findByText("LABDHCP")).toBeVisible();
  const statuses = () =>
    sent.filter(({ url }) => url.startsWith("/api/radvd/service/status"))
      .length;
  await waitFor(() => expect(statuses()).toBeGreaterThan(0));
  const before = statuses();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, "/api/radvd/service/reconfigure")).toHaveLength(1),
  );
  await waitFor(() => expect(statuses()).toBeGreaterThan(before));
});
