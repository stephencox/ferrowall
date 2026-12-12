import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, test } from "vitest";
import {
  answer,
  recordedForm,
  recording,
  sentBody,
  stubFetch,
} from "../test/recorded";
import { ModelForm } from "./ModelForm";
import type { FormDefinition } from "./types";

const form = recordedForm("OPNsense/Core/hasyncSettings") as FormDefinition;

function json(value: unknown) {
  return new Response(JSON.stringify(value), {
    status: 200,
    headers: { "content-type": "application/json; charset=UTF-8" },
  });
}

/** The stock GUI's answers: the recorded get, and `set` answering as given. */
function serve(
  set: () => Response,
  get = () => answer("hasync_get"),
  applied: unknown = { status: "ok" },
) {
  return stubFetch(({ url }) => {
    if (url === "/api/core/hasync/get") return get();
    if (url === "/api/core/hasync/set") return set();
    if (url === "/api/core/hasync/reconfigure") return json(applied);
    return new Response("", { status: 404 });
  });
}

function show(props: Partial<Parameters<typeof ModelForm>[0]> = {}) {
  render(
    <ModelForm
      form={form}
      get="/api/core/hasync/get"
      set="/api/core/hasync/set"
      apply="/api/core/hasync/reconfigure"
      {...props}
    />,
  );
}

const field = (id: string) => document.getElementById(id) as HTMLInputElement;

describe("the settings form", () => {
  test("an Apply the service refused shows its message as a warning", async () => {
    serve(
      () => answer("hasync_set_ok"),
      () => answer("hasync_get"),
      { status: "failed" },
    );
    show();
    await screen.findByLabelText("Sync compatibility");
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    // No status_msg: the status itself, as the stock dialog shows it.
    expect(await screen.findByRole("alert")).toHaveTextContent("failed");
  });

  test("the form shows the recorded values", async () => {
    serve(() => answer("hasync_set_ok"));
    show();
    const version =
      await screen.findByLabelText<HTMLSelectElement>("Sync compatibility");
    expect(version.value).toBe("1400");
    expect([...version.options].map((option) => option.text)).toEqual([
      "OPNsense 24.1 or below",
      "OPNsense 24.7 - 26.1",
      "OPNsense 26.7 or above",
    ]);
    const via = screen.getByLabelText<HTMLSelectElement>(
      "Synchronize all states via",
    );
    expect(via.selectedOptions[0]?.text).toBe("Disabled");
    expect(
      screen.getByLabelText("Disconnect dialup interfaces"),
    ).not.toBeChecked();
    expect(
      screen.getByRole("button", { name: "Services Nothing selected" }),
    ).toBeVisible();
    const services = document.getElementById(
      "hasync.syncitems",
    ) as HTMLSelectElement;
    expect(services.multiple).toBe(true);
    expect(services.options.length).toBeGreaterThan(10);
    expect(services.selectedOptions).toHaveLength(0);
    // The section titles, one of them with its link.
    expect(screen.getByText("General Settings")).toBeVisible();
    expect(
      screen.getByRole("link", { name: "Perform synchronization" }),
    ).toHaveAttribute("href", "/ui/core/hasync_status");
    expect(field("hasync.pfsyncpeerip").placeholder).toBe("224.0.0.240");
  });

  test("saving posts what the stock form posts", async () => {
    const sent = serve(() => answer("hasync_set_ok"));
    show({ apply: undefined });
    await screen.findByLabelText("Sync compatibility");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(sent.some(({ url }) => url.endsWith("/set"))).toBe(true),
    );
    const set = sent.find(({ url }) => url.endsWith("/set"));
    expect(set?.body).toBe(sentBody("hasync_set_ok"));
  });

  test("validation messages appear under their fields", async () => {
    serve(() => answer("hasync_set_invalid"));
    show();
    await userEvent.type(
      await screen.findByLabelText("Synchronize Peer IP"),
      "not an address",
    );
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    const peer = await screen.findByText(
      "Please specify a valid network segment or IP address.",
    );
    expect(peer.id).toBe("help_block_hasync.pfsyncpeerip");
    expect(field("hasync.pfsyncpeerip")).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(
      screen.getByText("Specify valid list of applications to sync."),
    ).toBeVisible();
  });

  test("a validation error on a hidden field is shown", async () => {
    serve(() =>
      json({
        result: "failed",
        validations: { "hasync.disablepreempt": "Not allowed here." },
      }),
    );
    show();
    await screen.findByLabelText("Sync compatibility");
    // An advanced field, hidden until advanced mode is on.
    expect(screen.queryByLabelText("Disable preempt")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    expect(await screen.findByText("Not allowed here.")).toBeVisible();
    expect(screen.getByLabelText("Disable preempt")).toBeInTheDocument();
    // The field's label and its entry in the error summary.
    expect(screen.getAllByText("Disable preempt")).toHaveLength(2);
    expect(
      screen.getByRole("checkbox", { name: "advanced mode" }),
    ).toBeChecked();
  });

  test("a validation error on another tab opens that tab", async () => {
    const general = form;
    const first = general.sections[1];
    const second = general.sections[3];
    if (!first || !second) throw new Error("no sections");
    const tabbed: FormDefinition = {
      sections: [{ type: false, children: [] }],
      advanced: false,
      help: false,
      tabs: [
        {
          tab_id: "one",
          tab_descr: "First",
          ...general,
          advanced: false,
          sections: [first],
        },
        {
          tab_id: "two",
          tab_descr: "Second",
          ...general,
          advanced: false,
          sections: [second],
        },
      ],
    };
    serve(() =>
      json({
        result: "failed",
        validations: { "hasync.syncitems": "Pick one." },
      }),
    );
    show({ form: tabbed, apply: undefined });
    expect(await screen.findByRole("tab", { name: "First" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Pick one.")).toBeVisible();
    expect(screen.getByRole("tab", { name: "Second" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });

  test("an escaped value shows and saves as typed", async () => {
    const stored = JSON.parse(recording("hasync_get").body) as {
      hasync: Record<string, unknown>;
    };
    stored.hasync.pfsyncpeerip = "a &amp; &lt;b&gt;";
    const sent = serve(
      () => answer("hasync_set_ok"),
      () => json(stored),
    );
    show({ apply: undefined });
    const peer = await screen.findByLabelText("Synchronize Peer IP");
    expect(peer).toHaveValue("a & <b>");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(sent.some(({ url }) => url.endsWith("/set"))).toBe(true),
    );
    const set = sent.find(({ url }) => url.endsWith("/set"));
    expect(JSON.parse(set?.body ?? "{}")).toMatchObject({
      hasync: { pfsyncpeerip: "a & <b>" },
    });
  });

  test("an advanced section hides only its title, not its plain fields", async () => {
    const plain = form.sections[2];
    if (!plain) throw new Error("no section");
    const sectioned: FormDefinition = {
      ...form,
      sections: [
        { type: false, children: [] },
        { ...plain, advanced: "true" },
      ],
    };
    serve(() => answer("hasync_set_ok"));
    show({ form: sectioned });
    expect(
      await screen.findByLabelText("Synchronize Config"),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/Configuration Synchronization Settings/),
    ).toBeNull();
  });

  test("an unknown field type still renders", async () => {
    const field = form.sections[1]?.children[4];
    if (!field) throw new Error("no field");
    const odd: FormDefinition = {
      ...form,
      sections: [
        {
          type: false,
          children: [
            {
              ...field,
              type: "hologram",
              label: "Odd",
            },
          ],
        },
      ],
    };
    serve(() => answer("hasync_set_ok"));
    show({ form: odd });
    const input = await screen.findByLabelText("Odd");
    expect(input).toHaveAttribute("readonly");
    expect(screen.getByText(/hologram/)).toBeVisible();
  });

  test("full help shows every field's help", async () => {
    serve(() => answer("hasync_set_ok"));
    show();
    await screen.findByLabelText("Sync compatibility");
    const help = screen.getByRole("checkbox", { name: "full help" });
    const helped = form.sections[1]?.children[3];
    if (!helped) throw new Error("no field");
    const text = helped.help as string;
    const first = text
      .replace(/<[^>]*>/g, "")
      .trim()
      .slice(0, 30);
    expect(
      screen.queryByText(
        new RegExp(first.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")),
      ),
    ).toBeNull();
    await userEvent.click(help);
    expect(
      screen.getByText(
        new RegExp(first.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")),
      ),
    ).toBeVisible();
  });

  test("apply runs only after a successful save", async () => {
    let answerWith = "hasync_set_invalid";
    const sent = serve(() => answer(answerWith));
    show();
    await screen.findByLabelText("Sync compatibility");
    const apply = screen.getByRole("button", { name: "Apply" });
    await userEvent.click(apply);
    await screen.findByText("Specify valid list of applications to sync.");
    expect(sent.some(({ url }) => url.endsWith("/reconfigure"))).toBe(false);
    answerWith = "hasync_set_ok";
    await userEvent.click(apply);
    await waitFor(() =>
      expect(sent.map(({ url }) => url.split("/").pop())).toEqual([
        "get",
        "set",
        "set",
        "reconfigure",
      ]),
    );
    expect(
      within(document.body).queryByText(
        "Specify valid list of applications to sync.",
      ),
    ).toBeNull();
  });
});

describe("the settings form on a phone", () => {
  test("Save sits in the action bar", async () => {
    serve(() => answer("hasync_set_ok"));
    show();
    await screen.findByLabelText("Sync compatibility");
    expect(
      screen.getByRole("button", { name: "Apply" }).closest("[data-actionbar]"),
    ).not.toBeNull();
  });

  test("a save with validation errors lists the failing fields", async () => {
    serve(() => answer("hasync_set_invalid"));
    show();
    await screen.findByLabelText("Sync compatibility");
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    const summary = await screen.findByText("Errors");
    const list = summary.closest("[role=alert]") as HTMLElement;
    expect(
      within(list).getByRole("button", { name: "Synchronize Peer IP" }),
    ).toBeVisible();
    expect(within(list).getAllByRole("button")).toHaveLength(2);
  });
});

describe("the error summary's entries", () => {
  const field = (id: string, label: string) => ({
    id,
    type: "text",
    label,
    help: false,
    hint: false,
    advanced: false,
    style: false,
    readonly: false,
    allownew: false,
  });
  const tab = (
    id: string,
    descr: string,
    children: ReturnType<typeof field>[],
  ) => ({
    tab_id: id,
    tab_descr: descr,
    advanced: false,
    help: false,
    sections: [{ type: false as const, children }],
  });
  const tabbed: FormDefinition = {
    advanced: false,
    help: false,
    sections: [],
    tabs: [
      tab("one", "First", [field("t.one", "Alpha")]),
      tab("two", "Second", [field("t.two", "Beta")]),
    ],
  };

  test("an entry for a field on another tab shows that tab and focuses the field", async () => {
    stubFetch(({ url }) => {
      if (url === "/api/t/get") return json({ t: { one: "", two: "" } });
      return json({
        result: "failed",
        validations: { "t.one": "Bad one.", "t.two": "Bad two." },
      });
    });
    render(<ModelForm form={tabbed} get="/api/t/get" set="/api/t/set" />);
    await screen.findByLabelText("Alpha");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    const summary = (await screen.findByText("Errors")).closest(
      "[role=alert]",
    ) as HTMLElement;
    // The first failed field's tab is the one shown; Beta's panel is hidden.
    expect(field_("t.two")).not.toBeVisible();
    await userEvent.click(
      within(summary).getByRole("button", { name: "Beta" }),
    );
    expect(field_("t.two")).toBeVisible();
    expect(field_("t.two")).toHaveFocus();
  });
});

const field_ = (id: string) => document.getElementById(id) as HTMLInputElement;
