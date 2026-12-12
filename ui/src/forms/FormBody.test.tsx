import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, test } from "vitest";
import { FormBody, type Messages, type Opened, type View } from "./FormBody";
import { fromModel } from "./model";
import type { FieldDefinition, FieldValue, FormDefinition } from "./types";

const field = (id: string, label: string): FieldDefinition => ({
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

// base_form.volt's sections: `static` has no toggle, `collapse` starts closed (26.7.10's
// Audit sections), any other opens and closes on its header.
const form: FormDefinition = {
  advanced: false,
  help: false,
  sections: [
    { type: false, children: [] },
    {
      type: "header",
      label: "General settings",
      static: "true",
      children: [field("rule.name", "Name")],
    },
    {
      type: "header",
      label: "Filter",
      children: [field("rule.port", "Port")],
    },
    {
      type: "header",
      label: "Audit",
      collapse: "true",
      children: [field("rule.note", "Note")],
    },
  ],
};

function Body({ errors = {}, opened }: { errors?: Messages; opened?: Opened }) {
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  return (
    <FormBody
      form={form}
      model={fromModel({}, form)}
      errors={errors}
      view={view}
      onView={setView}
      onChange={() => undefined}
      opened={opened}
    />
  );
}

test("sections open and close on their header, as the form marks them", async () => {
  render(<Body />);
  // Static: a plain title, its fields always shown.
  expect(
    screen.getByRole("heading", { name: "General settings" }),
  ).toBeVisible();
  expect(screen.queryByRole("button", { name: "General settings" })).toBeNull();
  expect(screen.getByLabelText("Name")).toBeVisible();
  // Collapsed at first, opened on its header.
  const audit = screen.getByRole("button", { name: "Audit" });
  expect(audit).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByLabelText("Note")).toBeNull();
  await userEvent.click(audit);
  expect(await screen.findByLabelText("Note")).toBeVisible();
  // Open at first, closed on its header.
  const filter = screen.getByRole("button", { name: "Filter" });
  expect(filter).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByLabelText("Port")).toBeVisible();
  await userEvent.click(filter);
  expect(filter).toHaveAttribute("aria-expanded", "false");
});

test("a collapsed section holding a failed field is shown", () => {
  render(<Body errors={{ "rule.note": "too long" }} />);
  expect(screen.getByLabelText("Note")).toBeVisible();
  expect(screen.getByRole("button", { name: "Audit" })).toHaveAttribute(
    "aria-expanded",
    "true",
  );
});

test("a page's rule opens a section, and a new answer starts it over", async () => {
  const rule =
    (open: boolean): Opened =>
    (section) =>
      section.label === "Audit" ? open : undefined;
  const { rerender } = render(<Body opened={rule(true)} />);
  const audit = screen.getByRole("button", { name: "Audit" });
  expect(audit).toHaveAttribute("aria-expanded", "true");
  await userEvent.click(audit);
  expect(audit).toHaveAttribute("aria-expanded", "false");
  rerender(<Body opened={rule(false)} />);
  rerender(<Body opened={rule(true)} />);
  expect(screen.getByRole("button", { name: "Audit" })).toHaveAttribute(
    "aria-expanded",
    "true",
  );
});

test("info fields show their text or description once decoded, info_link as a link", () => {
  const info: FormDefinition = {
    advanced: false,
    help: false,
    sections: [
      {
        type: false,
        children: [
          { ...field("rule.note", "Note"), type: "info" },
          { ...field("rule.kind", "Kind"), type: "info" },
          { ...field("rule.url", "Link"), type: "info_link" },
        ],
      },
    ],
  };
  const data = {
    rule: {
      note: "&lt;b&gt;bold&lt;/b&gt; &amp; more",
      kind: "1",
      "%kind": "Enabled",
      url: "https://lab.example.test/page",
    },
  };
  const view = { advanced: false, help: false, tab: 0 };
  render(
    <FormBody
      form={info}
      model={fromModel(data, info)}
      errors={{}}
      view={view}
      onView={() => undefined}
      onChange={() => undefined}
    />,
  );
  // The API's escaping undone once, as jQuery's append() parses it: shown as text.
  expect(screen.getByText("<b>bold</b> & more")).toBeVisible();
  expect(screen.getByText("Enabled")).toBeVisible();
  expect(screen.queryByText("1")).toBeNull();
  const link = screen.getByRole("link", {
    name: "https://lab.example.test/page",
  });
  expect(link).toHaveAttribute("href", "https://lab.example.test/page");
  expect(link).toHaveAttribute("target", "_blank");
  expect(link).toHaveAttribute("rel", "noreferrer noopener");
});

test("an empty select says its hint, else Nothing selected; advanced fields wear a cog", () => {
  const selects: FormDefinition = {
    advanced: true,
    help: false,
    sections: [
      {
        type: false,
        children: [
          {
            ...field("rule.ports", "Ports"),
            type: "select_multiple",
            hint: "Any port",
          },
          { ...field("rule.hosts", "Hosts"), type: "select_multiple" },
          {
            ...field("rule.queue", "Queue"),
            type: "dropdown",
            advanced: "true",
          },
        ],
      },
    ],
  };
  const data = {
    rule: {
      ports: { "22": { value: "SSH", selected: 0 } },
      hosts: { a: { value: "A", selected: 0 } },
      queue: {},
    },
  };
  render(
    <FormBody
      form={selects}
      model={fromModel(data, selects)}
      errors={{}}
      view={{ advanced: true, help: false, tab: 0 }}
      onView={() => undefined}
      onChange={() => undefined}
    />,
  );
  expect(screen.getByText("Any port")).toBeVisible();
  // The hosts and the queue (a single select with nothing to choose).
  expect(screen.getAllByText("Nothing selected")).toHaveLength(2);
  const queue = screen.getByLabelText("Queue").closest("[data-field]");
  expect(queue?.querySelector("[data-advanced-mark]")).not.toBeNull();
  const ports = screen.getByLabelText("Ports").closest("[data-field]");
  expect(ports?.querySelector("[data-advanced-mark]")).toBeNull();
});

test("a search shows the fields matching it, their sections opened", () => {
  const searched = (search: string) =>
    render(
      <FormBody
        form={{
          ...form,
          sections: form.sections.map((section) =>
            section.label === "Audit"
              ? {
                  ...section,
                  children: [
                    { ...field("rule.note", "Note"), help: "Free text" },
                  ],
                }
              : section,
          ),
        }}
        model={fromModel({}, form)}
        errors={{}}
        view={{ advanced: false, help: false, tab: 0 }}
        onView={() => undefined}
        onChange={() => undefined}
        search={search}
      />,
    );
  // A field by its help text: its collapsed section opens, the others go.
  const first = searched("free");
  expect(screen.getByLabelText("Note")).toBeVisible();
  expect(screen.queryByLabelText("Name")).toBeNull();
  expect(screen.queryByLabelText("Port")).toBeNull();
  expect(screen.queryByRole("heading", { name: "Filter" })).toBeNull();
  first.unmount();
  // A section by its title: all of its fields.
  const second = searched("general");
  expect(screen.getByLabelText("Name")).toBeVisible();
  expect(screen.queryByLabelText("Port")).toBeNull();
  second.unmount();
  searched("nowhere to be found");
  expect(screen.getByText("No matches found")).toBeVisible();
});

// A tokenize multi-select taking typed values (26.7.10's `allownew`).
const tokens: FormDefinition = {
  advanced: false,
  help: false,
  sections: [
    {
      type: false,
      children: [
        {
          ...field("rule.hosts", "Hosts"),
          type: "select_multiple",
          style: "tokenize",
          allownew: "true",
        },
      ],
    },
  ],
};

function Tokens({ changed }: { changed: FieldValue[] }) {
  const [model, setModel] = useState(() =>
    fromModel(
      {
        rule: {
          hosts: {
            a: { value: "A", selected: 1 },
            b: { value: "B", selected: 0 },
          },
        },
      },
      tokens,
    ),
  );
  return (
    <FormBody
      form={tokens}
      model={model}
      errors={{}}
      view={{ advanced: false, help: false, tab: 0 }}
      onView={() => undefined}
      onChange={(id, value) => {
        changed.push(value);
        setModel({ ...model, values: { ...model.values, [id]: value } });
      }}
    />
  );
}

test("a tokenize field shows its values as tokens and still adds a free value", async () => {
  const changed: FieldValue[] = [];
  const { container } = render(<Tokens changed={changed} />);
  const hosts = screen.getByRole("combobox", { name: "Hosts" });
  expect(hosts).toHaveTextContent("A");
  // tokenize2 draws tokens, not a selectpicker's button: only the Add row's button is there.
  expect(
    [...container.querySelectorAll("button")].map(
      (button) => button.textContent,
    ),
  ).toEqual(["Add"]);
  await userEvent.type(screen.getByRole("textbox", { name: "Add" }), "c.test");
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  expect(changed).toEqual([["a", "c.test"]]);
  expect(
    [...hosts.querySelectorAll(".MuiChip-label")].map(
      (chip) => chip.textContent,
    ),
  ).toEqual(["A", "c.test"]);
});
