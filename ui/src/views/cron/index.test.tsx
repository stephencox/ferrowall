import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { CronIndex } from "./index";

function serve() {
  return stubFetch(({ url }) => {
    if (url === "/ferrowall/forms/OPNsense/Cron/dialogEdit")
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Cron/dialogEdit")),
        { status: 200 },
      );
    if (url === "/ferrowall/forms/OPNsense/Cron/dialogEdit/grid/dialogEdit")
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Cron/dialogEdit", "grid")),
        {
          status: 200,
        },
      );
    if (url === "/api/cron/settings/search_jobs")
      return new Response(
        recording("cron_search_all").body.replace(
          /<uuid>/g,
          (_, at: number) =>
            `00000000-0000-4000-8000-${String(at).padStart(12, "0")}`,
        ),
        {
          status: 200,
        },
      );
    if (
      url === "/api/cron/settings/get_job/00000000-0000-4000-8000-000000000001"
    )
      return new Response(recording("cron_get_job").body, { status: 200 });
    if (url === "/api/cron/service/reconfigure")
      return new Response('{"status":"ok"}', { status: 200 });
    return new Response("", { status: 404 });
  });
}

test("the cron page lists jobs and applies", async () => {
  const sent = serve();
  render(<CronIndex />);
  expect(await screen.findByRole("tab", { name: "Jobs" })).toBeVisible();
  expect(await screen.findByText("zeta")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(sent.map(({ url, method }) => `${method} ${url}`)).toContain(
      "POST /api/cron/service/reconfigure",
    ),
  );
});

test("a job's own address opens it for editing", async () => {
  window.history.replaceState(
    null,
    "",
    "/ui/cron/item/open/00000000-0000-4000-8000-000000000001",
  );
  serve();
  render(<CronIndex />);
  const dialog = await screen.findByRole("dialog", { name: "Edit job" });
  expect(await within(dialog).findByLabelText("Hours")).toHaveValue("1");
});
