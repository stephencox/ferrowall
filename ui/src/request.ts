// A request an effect answers: the inputs the effect reads, renewed whenever one of them
// changes and on `again()` (a reload after a save, an outside signal such as a counter or
// the time a tab was shown). An effect that depends on the request alone runs once for
// each: on mount, after any input changes, and after each `again()`, as an effect listing
// its inputs and a reload counter would.
import { useCallback, useState } from "react";

export function useRequest<T extends object>(inputs: T): [T, () => void] {
  const [request, setRequest] = useState(inputs);
  // A changed input is a new request at once, before this render is drawn (React's
  // "adjusting state when a prop changes"), so its effect runs after the same commit.
  const changed = (Object.keys(inputs) as Array<keyof T>).some(
    (name) => !Object.is(inputs[name], request[name]),
  );
  if (changed) setRequest(inputs);
  const again = useCallback(() => setRequest((now) => ({ ...now })), []);
  return [request, again];
}
