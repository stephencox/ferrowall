import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { CoreHasync } from "./hasync";

test("the ha settings page saves, then applies", async () => {
  const sent = stubFetch(({ url }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === "/ferrowall/forms/OPNsense/Core/hasyncSettings")
      return ok(JSON.stringify(recordedForm("OPNsense/Core/hasyncSettings")));
    if (url === "/api/core/hasync/get") return ok(recording("hasync_get").body);
    if (url === "/api/core/hasync/set") return ok('{"result":"saved"}');
    if (url === "/api/core/hasync/reconfigure") return ok('{"status":"ok"}');
    return new Response("", { status: 404 });
  });
  render(<CoreHasync />);
  // An empty multiple select says so, as the stock selectpicker's noneSelectedText does.
  expect(await screen.findByText("Nothing selected")).toBeVisible();
  await userEvent.click(await screen.findByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(
      sent.filter(({ method }) => method === "POST").map(({ url }) => url),
    ).toEqual(["/api/core/hasync/set", "/api/core/hasync/reconfigure"]),
  );
});
