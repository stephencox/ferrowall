import { act, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import {
  TranslationsProvider,
  useTranslations,
  useTranslationsReady,
} from "./i18n";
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

/** A promise and its resolvers, for a catalogue that answers when the test says. */
function deferred<T>() {
  let resolve: (value: T) => void = () => {};
  let reject: (reason: unknown) => void = () => {};
  const promise = new Promise<T>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}

/** Draws "Search" once the catalogue is ready, noting every text it drew. */
function Gated({ drawn }: { drawn: string[] }) {
  const t = useTranslations();
  if (!useTranslationsReady()) return <span>waiting</span>;
  drawn.push(t("Search"));
  return <span>{t("Search")}</span>;
}

test("a page waits for the catalogue", async () => {
  const catalogue = deferred<Record<string, string>>();
  const drawn: string[] = [];
  render(
    <TranslationsProvider boot={catalogue.promise}>
      <Gated drawn={drawn} />
    </TranslationsProvider>,
  );
  expect(screen.getByText("waiting")).toBeInTheDocument();
  await act(async () => catalogue.resolve({ Search: "Suchen" }));
  expect(await screen.findByText("Suchen")).toBeInTheDocument();
  expect(drawn.every((text) => text === "Suchen")).toBe(true);
});

test("a failed catalogue lets the page mount in English", async () => {
  const catalogue = deferred<Record<string, string>>();
  render(
    <TranslationsProvider boot={catalogue.promise}>
      <Gated drawn={[]} />
    </TranslationsProvider>,
  );
  await act(async () => catalogue.reject(new Error("HTTP 500")));
  expect(await screen.findByText("Search")).toBeInTheDocument();
});

test("the catalogue given at boot is not asked for again", async () => {
  const sent = stubFetch(() => new Response("{}", { status: 200 }));
  render(
    <TranslationsProvider boot={Promise.resolve({ Search: "Suchen" })}>
      <Gated drawn={[]} />
    </TranslationsProvider>,
  );
  expect(await screen.findByText("Suchen")).toBeInTheDocument();
  expect(sent).toEqual([]);
});

test("outside a provider nothing is waited for", () => {
  render(<Gated drawn={[]} />);
  expect(screen.getByText("Search")).toBeInTheDocument();
});
