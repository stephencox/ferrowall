import { render, screen } from "@testing-library/react";
import { describe, expect, test } from "vitest";
import { Row as LegacyRow } from "../legacy_page";
import { CheckRow, Row, Section, TextRow } from "./common";

/** The declarations the document gives `selector` inside a media rule whose text has `query`. */
function inMedia(query: string, selector: string): string[] {
  const found: string[] = [];
  for (const tag of document.querySelectorAll("style")) {
    for (const rule of tag.sheet?.cssRules ?? []) {
      if (!(rule instanceof CSSMediaRule)) continue;
      if (!rule.conditionText.replace(/\s/g, "").includes(query)) continue;
      for (const inner of rule.cssRules) {
        if (inner instanceof CSSStyleRule && inner.selectorText === selector) {
          found.push(inner.style.cssText);
        }
      }
    }
  }
  return found;
}

describe("interfaces Row", () => {
  test("keeps its help, its error and its button, and stacks below md", () => {
    render(
      <Section title="Basic">
        <Row title="Name">
          <input aria-label="name" aria-invalid="true" />
          <p>Name is required</p>
          <button type="button">Generate</button>
          <p>The full help text</p>
        </Row>
      </Section>,
    );
    expect(screen.getByText("The full help text")).toBeVisible();
    expect(screen.getByText("Name is required")).toBeVisible();
    expect(screen.getByRole("button", { name: "Generate" })).toBeVisible();

    // (jsdom serializes `border-bottom: none` as `medium`.) emotion writes the row's `sx` as media rules in the document; jsdom reads them back.
    const row = screen.getByText("Name").closest("tr");
    const rowClass = [...(row?.classList ?? [])].find((name) =>
      name.startsWith("css-"),
    );
    expect(rowClass).toBeDefined();
    expect(inMedia("(min-width:0px)", `.${rowClass}`).join(" ")).toContain(
      "display: block",
    );
    expect(inMedia("(min-width:900px)", `.${rowClass}`).join(" ")).toContain(
      "display: table-row",
    );

    // the Section's table and its groups are blocks too, or they size to their content
    for (const tag of ["table", "thead", "tbody"]) {
      const table = screen.getByText("Basic").closest("table");
      const element = tag === "table" ? table : table?.querySelector(tag);
      const cls = [...(element?.classList ?? [])].find((name) =>
        name.startsWith("css-"),
      );
      expect(inMedia("(min-width:0px)", `.${cls}`).join(" ")).toContain(
        "display: block",
      );
    }
    const tableClass = [
      ...(screen.getByText("Basic").closest("table")?.classList ?? []),
    ].find((name) => name.startsWith("css-"));
    expect(inMedia("(min-width:900px)", `.${tableClass}`).join(" ")).toContain(
      "display: table",
    );

    // a heading row and its cell are blocks, and no cell keeps the theme's fixed height
    const headRow = screen.getByText("Basic").closest("tr");
    const headRowClass = [...(headRow?.classList ?? [])].find((name) =>
      name.startsWith("css-"),
    );
    expect(inMedia("(min-width:0px)", `.${headRowClass}`).join(" ")).toContain(
      "display: block",
    );
    for (const cell of [
      screen.getByText("Basic").closest("th,td"),
      screen.getByText("Name").closest("td"),
    ]) {
      const cls = [...(cell?.classList ?? [])].find((name) =>
        name.startsWith("css-"),
      );
      expect(inMedia("(min-width:0px)", `.${cls}`).join(" ")).toContain(
        "height: auto",
      );
      expect(inMedia("(min-width:900px)", `.${cls}`).join(" ")).toContain(
        "height: 36px",
      );
    }

    const title = screen.getByText("Name").closest("td");
    const titleClass = [...(title?.classList ?? [])].find((name) =>
      name.startsWith("css-"),
    );
    expect(inMedia("(max-width:899.95px)", `.${titleClass}`).join(" ")).toMatch(
      /border-bottom: (none|medium)/,
    );
  });

  test("help text wraps anywhere below md and normally from md", () => {
    const example = "OU=Freelancers,O=Company,DC=example,DC=com;CN=Users";
    render(
      <table>
        <tbody>
          <TextRow
            form={{}}
            onChange={() => undefined}
            name="a"
            label="Field"
            help={`Text ${example}`}
          />
          <CheckRow
            form={{}}
            onChange={() => undefined}
            name="b"
            title="Box"
            label="Tick"
            help={`Check ${example}`}
          />
          <LegacyRow title="Legacy" showHelp help={`Legacy ${example}`}>
            <span>control</span>
          </LegacyRow>
        </tbody>
      </table>,
    );
    for (const prefix of ["Text ", "Check ", "Legacy "]) {
      const help = screen.getByText(`${prefix}${example}`);
      const cls = [...help.classList].find((name) => name.startsWith("css-"));
      expect(cls).toBeDefined();
      expect(inMedia("(min-width:0px)", `.${cls}`).join(" ")).toContain(
        "overflow-wrap: anywhere",
      );
      expect(inMedia("(min-width:900px)", `.${cls}`).join(" ")).toContain(
        "overflow-wrap: normal",
      );
    }
  });
});

describe("interfaces Row with no title", () => {
  test("draws no label block below md, and keeps it from md", () => {
    render(
      <Section title="Basic">
        <Row title="">
          <p>Only the control</p>
        </Row>
        <Row title="Named">
          <p>Another</p>
        </Row>
      </Section>,
    );
    const cell = (text: string) => {
      const found = screen
        .getByText(text)
        .closest("td")?.previousElementSibling;
      if (!found) throw new Error("no title cell");
      return found;
    };
    const classOf = (element: Element) =>
      [...element.classList].find((name) => name.startsWith("css-"));
    const empty = `.${classOf(cell("Only the control"))}`;
    const named = `.${classOf(cell("Another"))}`;
    expect(inMedia("(min-width:0px)", empty).join(" ")).toContain(
      "display: none",
    );
    expect(inMedia("(min-width:900px)", empty).join(" ")).toContain(
      "display: table-cell",
    );
    expect(inMedia("(min-width:0px)", named).join(" ")).toContain(
      "display: block",
    );
  });
});
