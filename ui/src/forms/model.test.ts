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
      { value: "1400", label: "OPNsense 24.7 - 26.1", optgroup: "" },
      { value: "1500", label: "OPNsense 26.7 or above", optgroup: "" },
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

/** setFormData(): a list of options without keys is keyed by position (the Interfaces
 * settings' VLAN filter answers so), and its selection is kept. */
test("an option list without keys is keyed by its positions", () => {
  const form = recordedForm(
    "OPNsense/Interfaces/dialogSettings",
  ) as FormDefinition;
  const answer = JSON.parse(
    recording("interfaces_settings_get").body,
  ) as unknown;
  const model = fromModel(answer, form);
  expect(model.values["settings.disablevlanhwfilter"]).toEqual(["2"]);
  expect(
    model.options["settings.disablevlanhwfilter"]?.map((o) => o.value),
  ).toEqual(["0", "1", "2"]);
});

test("a field's path skips a part the data lacks, as setFormData() does", () => {
  // Monit's general form (monit.general.*) over get_general's {"monit": {...}}.
  const general = recordedForm("OPNsense/Monit/general") as FormDefinition;
  const model = fromModel(
    JSON.parse(recording("monit_settings_get_general").body) as unknown,
    general,
  );
  expect(model.values["monit.general.mailserver"]).toEqual(["192.0.2.25"]);
  expect(model.values["monit.general.enabled"]).toBe(true);
  expect(model.values["monit.general.httpdUsername"]).toBe("lab");
});
