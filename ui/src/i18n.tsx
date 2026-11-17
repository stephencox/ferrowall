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

export function TranslationsProvider({ children }: { children: ReactNode }) {
  const [catalog, setCatalog] = useState<ReadonlyMap<string, string>>(
    () => new Map(),
  );
  useEffect(() => {
    call<Record<string, string>>("GET", "/ferrowall/translations").then(
      (entries) => setCatalog(new Map(Object.entries(entries))),
      // Without a catalog the msgids, which are English, show.
      () => {},
    );
  }, []);
  const translate = useCallback<Translate>(
    (msgid) => catalog.get(msgid) ?? msgid,
    [catalog],
  );
  return (
    <Translations.Provider value={translate}>{children}</Translations.Provider>
  );
}

export function useTranslations(): Translate {
  return useContext(Translations);
}
