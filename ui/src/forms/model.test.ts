import { describe, expect, test } from "vitest";
import { recordedForm, recording, sentBody } from "../test/recorded";
import { fromModel, toModel } from "./model";
import type { FormDefinition } from "./types";

const form = recordedForm("OPNsense/Core/hasyncSettings") as FormDefinition;
const stored = JSON.parse(recording("hasync_get").body) as unknown;

describe("fromModel and toModel", () => {
  test("the recorded values map to the form's fields", () => {
    const model = fromModel(stored, form);
    expect(model.values["hasync.pfsyncversion"]).toEqual(["1400"]);
    expect(model.values["hasync.pfsyncinterface"]).toEqual([""]);
    expect(model.values["hasync.disablepreempt"]).toBe(false);
    expect(model.values["hasync.pfsyncpeerip"]).toBe("");
    expect(model.options["hasync.pfsyncversion"]).toEqual([
      { value: "1301", label: "OPNsense 24.1 or below", optgroup: "" },
      { value: "1400", label: "OPNsense 24.7 or above", optgroup: "" },
    ]);
  });

  test("an unchanged form posts what the stock form posts", () => {
    const model = fromModel(stored, form);
    expect(JSON.stringify(toModel(form, model.values))).toBe(
      sentBody("hasync_set_ok"),
    );
  });

  test("a dropdown with nothing selected holds the option the browser shows", () => {
    // A native select shows its first option, and getFormData() posts it.
    const model = fromModel(
      {
        hasync: {
          pfsyncversion: {
            "1301": { value: "old", selected: 0 },
            "1400": { value: "new", selected: 0 },
          },
          syncitems: { a: { value: "A", selected: 0 } },
        },
      },
      form,
    );
    expect(model.values["hasync.pfsyncversion"]).toEqual(["1301"]);
    // A multiple select shows nothing selected.
    expect(model.values["hasync.syncitems"]).toEqual([]);
  });

  test("escaped text is decoded once", () => {
    const model = fromModel(
      { hasync: { pfsyncpeerip: "a &amp;amp; &lt;b&gt;" } },
      form,
    );
    expect(model.values["hasync.pfsyncpeerip"]).toBe("a &amp; <b>");
  });
});
