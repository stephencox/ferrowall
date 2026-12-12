import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, test, vi } from "vitest";
import type { FormDefinition } from "../forms/types";
import { recordedForm, recording, stubFetch } from "../test/recorded";
import { Themed } from "../theme";
import { EditDialog } from "./EditDialog";

const form = recordedForm("OPNsense/Cron/dialogEdit") as FormDefinition;

const reply = (name: string) =>
  new Response(recording(name).body, {
    status: 200,
    headers: { "content-type": "application/json; charset=UTF-8" },
  });

/** `matchMedia` answering `(min-width:Npx)` queries for a viewport of `width`. */
function viewport(width: number) {
  vi.stubGlobal("matchMedia", (query: string) => {
    const min = /min-width:\s*([\d.]+)px/.exec(query);
    const max = /max-width:\s*([\d.]+)px/.exec(query);
    const matches = min
      ? width >= Number(min[1])
      : max
        ? width <= Number(max[1])
        : false;
    return {
      matches,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    };
  });
}

function dialog() {
  return (
    <Themed>
      <EditDialog
        title="Job"
        form={form}
        get="/api/cron/settings/get_job/"
        save="/api/cron/settings/add_job/"
        onClose={() => undefined}
        onSaved={() => undefined}
      />
    </Themed>
  );
}

afterEach(() => vi.unstubAllGlobals());

describe("the edit dialog", () => {
  test("on a phone it fills the screen", async () => {
    viewport(390);
    stubFetch(() => reply("cron_get_job_new"));
    render(dialog());
    await screen.findByLabelText("Minutes");
    expect(document.querySelector(".MuiDialog-paper")?.className).toContain(
      "MuiDialog-paperFullScreen",
    );
  });

  test("on a desktop it does not", async () => {
    viewport(1440);
    stubFetch(() => reply("cron_get_job_new"));
    render(dialog());
    await screen.findByLabelText("Minutes");
    expect(document.querySelector(".MuiDialog-paper")?.className).not.toContain(
      "MuiDialog-paperFullScreen",
    );
  });

  test("rotating the phone keeps what was typed", async () => {
    viewport(390);
    stubFetch(() => reply("cron_get_job_new"));
    const { rerender } = render(dialog());
    const minutes = await screen.findByLabelText("Minutes");
    await userEvent.clear(minutes);
    await userEvent.type(minutes, "42");
    viewport(900);
    rerender(dialog());
    expect(document.querySelector(".MuiDialog-paper")?.className).not.toContain(
      "MuiDialog-paperFullScreen",
    );
    expect(screen.getByLabelText("Minutes")).toHaveValue("42");
  });

  test("a failed save lists the failing fields above the form", async () => {
    viewport(390);
    stubFetch(({ url }) =>
      url.includes("add_job")
        ? reply("cron_add_invalid")
        : reply("cron_get_job_new"),
    );
    render(dialog());
    await screen.findByLabelText("Minutes");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    const summary = await screen.findByRole("alert");
    expect(within(summary).getByText("Errors")).toBeVisible();
    expect(
      within(summary).getByRole("button", { name: "Minutes" }),
    ).toBeVisible();
  });

  test("an entry the form search hides clears the search and focuses its field", async () => {
    viewport(390);
    stubFetch(({ url }) =>
      url.includes("add_job")
        ? reply("cron_add_invalid")
        : reply("cron_get_job_new"),
    );
    render(dialog());
    await screen.findByLabelText("Minutes");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    const summary = await screen.findByRole("alert");
    await userEvent.type(screen.getByLabelText("Search form"), "zzzz");
    expect(screen.queryByLabelText("Minutes")).toBeNull();
    await userEvent.click(
      within(summary).getByRole("button", { name: "Minutes" }),
    );
    expect(screen.getByLabelText("Search form")).toHaveValue("");
    expect(screen.getByLabelText("Minutes")).toHaveFocus();
  });
});
