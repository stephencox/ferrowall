import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { UnboundGeneral } from "./general";
import { posted, serveUnbound } from "./testing";

test("General's Apply saves the form, then posts reconfigure_general", async () => {
  const sent = serveUnbound({
    "/api/unbound/settings/set": () => '{"result":"saved"}',
    "/api/unbound/service/reconfigure_general": () => '{"status":"ok"}',
  });
  render(<UnboundGeneral />);
  await screen.findByLabelText("Listen Port");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(
      posted(sent, "/api/unbound/service/reconfigure_general"),
    ).toHaveLength(1),
  );
  const order = sent
    .filter(({ method }) => method === "POST")
    .map(({ url }) => url)
    .filter((url) => !url.endsWith("/status"));
  expect(order).toEqual([
    "/api/unbound/settings/set",
    "/api/unbound/service/reconfigure_general",
  ]);
});
