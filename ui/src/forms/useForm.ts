import { useEffect, useState } from "react";
import { call } from "../api";
import type { FormDefinition, FormGrid } from "./types";

/** An installed form (`controllers/<vendor>/<module>/forms/<name>.xml`), or its grid. */
export function useForm(
  vendor: string,
  module: string,
  name: string,
): FormDefinition | Error | undefined {
  return useDefinition<FormDefinition>(
    `/ferrowall/forms/${vendor}/${module}/${name}`,
  );
}

export function useFormGrid(
  vendor: string,
  module: string,
  name: string,
  id: string,
): FormGrid | Error | undefined {
  return useDefinition<FormGrid>(
    `/ferrowall/forms/${vendor}/${module}/${name}/grid/${id}`,
  );
}

function useDefinition<T>(url: string): T | Error | undefined {
  const [found, setFound] = useState<{ url: string; value: T | Error }>();
  useEffect(() => {
    call<T>("GET", url).then(
      (value) => setFound({ url, value }),
      (error: unknown) =>
        setFound({
          url,
          value: error instanceof Error ? error : new Error(String(error)),
        }),
    );
  }, [url]);
  return found?.url === url ? found.value : undefined;
}
