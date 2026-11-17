import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { TranslationsProvider, useTranslations } from "./i18n";
import { stubFetch } from "./test/recorded";

function Label({ msgid }: { msgid: string }) {
  const t = useTranslations();
  return <span>{t(msgid)}</span>;
}

test("t translates and falls back to the msgid", async () => {
  stubFetch(
    () =>
      new Response(JSON.stringify({ Save: "Speichern" }), {
        status: 200,
        headers: { "content-type": "application/json; charset=UTF-8" },
      }),
  );
  render(
    <TranslationsProvider>
      <Label msgid="Save" />
      <Label msgid="Apply" />
      <Label msgid="constructor" />
    </TranslationsProvider>,
  );
  expect(await screen.findByText("Speichern")).toBeInTheDocument();
  expect(screen.getByText("Apply")).toBeInTheDocument();
  expect(screen.getByText("constructor")).toBeInTheDocument();
});

test("without a catalog the msgids show", () => {
  stubFetch(() => new Response("", { status: 500 }));
  render(
    <TranslationsProvider>
      <Label msgid="Save" />
    </TranslationsProvider>,
  );
  expect(screen.getByText("Save")).toBeInTheDocument();
});
