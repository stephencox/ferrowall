// The lock stock's action widgets keep (IPsec Tunnels' and OpenVPN Clients' `locked`): while
// an action runs its control spins, the list isn't asked again on ticks, other controls do
// nothing, and once it is done the list is asked anew. `key` drives the widget's load: it
// grows with each tick and each action done, and stays put while one runs.
import { useState } from "react";

export function useLocked(tick: number) {
  const [busy, setBusy] = useState<{ control: string; key: number }>();
  const [done, setDone] = useState(0);
  const key = busy === undefined ? tick + done : busy.key;
  const run = async (control: string, action: () => Promise<unknown>) => {
    if (busy !== undefined) return;
    setBusy({ control, key });
    try {
      await action();
    } catch {
      // Stock asks the list again whatever the action answered.
    }
    setBusy(undefined);
    setDone((count) => count + 1);
  };
  return { key, busy: busy?.control, run };
}
