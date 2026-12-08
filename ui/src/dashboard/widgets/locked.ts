// The lock stock's action widgets keep (IPsec Tunnels' and OpenVPN Clients' `locked`): while
// an action runs its control spins, the list isn't asked again on ticks, and other controls
// do nothing; once the action has answered the list is asked anew, and the lock holds until
// that answer is in (stock awaits its refresh before unlocking), so no control acts on a
// row that has changed. `key` drives the widget's load; `loading()` wraps the load so the
// lock knows when the refresh has settled.
import { useRef, useState } from "react";

interface Busy {
  control: string;
  key: number;
  refreshing: boolean;
}

export function useLocked(tick: number) {
  const [busy, setBusy] = useState<Busy>();
  const [done, setDone] = useState(0);
  const current = useRef<Busy | undefined>(undefined);
  const set = (next: Busy | undefined) => {
    current.current = next;
    setBusy(next);
  };
  const key = busy !== undefined && !busy.refreshing ? busy.key : tick + done;
  const run = async (control: string, action: () => Promise<unknown>) => {
    if (current.current !== undefined) return;
    const acting: Busy = { control, key, refreshing: false };
    set(acting);
    try {
      await action();
    } catch {
      // Stock asks the list again whatever the action answered.
    }
    set({ ...acting, refreshing: true });
    setDone((count) => count + 1);
  };
  const loading =
    <T>(load: () => Promise<T>) =>
    async (): Promise<T> => {
      const refresh = current.current?.refreshing === true;
      try {
        return await load();
      } finally {
        if (refresh && current.current?.refreshing === true) set(undefined);
      }
    };
  return { key, busy: busy?.control, run, loading };
}
