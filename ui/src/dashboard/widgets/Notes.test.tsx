import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget } from "../../test/widget";
import { Notes } from "./Notes";

afterEach(() => vi.unstubAllGlobals());

const TRANSLATIONS = { title: "Notes", titleedit: "Note editor" };

test("the note as text, its lines kept", () => {
  renderWidget(
    Notes,
    {},
    {
      translations: TRANSLATIONS,
      config: { note: "line one\n<b>line two</b>" },
    },
  );
  const note = screen.getByText(/line one/);
  expect(note.textContent).toBe("line one\n<b>line two</b>");
  expect(note).toHaveStyle({ whiteSpace: "pre-wrap" });
});

test("its option is the note, edited in the note editor", () => {
  expect(Notes.options?.(TRANSLATIONS)).toEqual({
    note: { title: "Notes", type: "textarea", default: "" },
  });
  expect(Notes.dialogTitle?.(TRANSLATIONS)).toBe("Note editor");
});
