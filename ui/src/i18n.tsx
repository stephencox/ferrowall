// The UI's own texts in the user's language: OPNsense's msgids, looked up in the catalog
// the server serves for the signed-in user (/ferrowall/translations).
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import { call } from "./api";

type Translate = (msgid: string) => string;

const Translations = createContext<Translate>((msgid) => msgid);
/** Whether the catalog is in, or failed: outside a provider there is none to wait for. */
const Ready = createContext(true);

interface Catalog {
  entries: ReadonlyMap<string, string>;
  ready: boolean;
}

/** `boot`: the catalog's request, already started (main.tsx); without it, one is made. */
export function TranslationsProvider({
  children,
  boot,
}: {
  children: ReactNode;
  boot?: Promise<Record<string, string>>;
}) {
  const [catalog, setCatalog] = useState<Catalog>(() => ({
    entries: new Map(),
    ready: false,
  }));
  useEffect(() => {
    (
      boot ?? call<Record<string, string>>("GET", "/ferrowall/translations")
    ).then(
      // The entries and readiness change together, so a page waiting on readiness draws
      // in the user's language from its first render.
      (entries) =>
        setCatalog({ entries: new Map(Object.entries(entries)), ready: true }),
      // Without a catalog the msgids, which are English, show.
      () => setCatalog((current) => ({ ...current, ready: true })),
    );
  }, [boot]);
  const translate = useCallback<Translate>(
    (msgid) => catalog.entries.get(msgid) ?? msgid,
    [catalog.entries],
  );
  return (
    <Ready.Provider value={catalog.ready}>
      <Translations.Provider value={translate}>
        {children}
      </Translations.Provider>
    </Ready.Provider>
  );
}

export function useTranslations(): Translate {
  return useContext(Translations);
}

/** True once the catalog is in or its request failed: a page waits for it before drawing. */
export function useTranslationsReady(): boolean {
  return useContext(Ready);
}
