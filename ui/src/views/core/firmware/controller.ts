// firmware.volt's script, outside React: the update status (updateStatus), an action started
// and followed to its end (backend, trackStatus), the package lists (packagesInfo), the
// detail dialogs, and the wait for a reboot (rebootWait). It keeps the page's state and
// hands every change to `update`.
import { call } from "../../../api";
import { peek } from "../../../lastData";

export const TABS = [
  "status",
  "settings",
  "changelog",
  "updates",
  "plugins",
  "packages",
] as const;
export const UPDATES = TABS.indexOf("updates");
export const PLUGINS = TABS.indexOf("plugins");

export interface Package {
  name: string;
  version: string;
  comment: string;
  flatsize: string;
  locked: string;
  license: string;
  repository: string;
  provided: string;
  installed: string;
  configured: string;
  tier?: string | null;
}

export interface Info {
  product_id: string;
  product_version: string;
  package: Package[];
  plugin: Package[];
  changelog: { version: string; date: string }[];
  product: Record<string, unknown> | unknown[];
}

export interface UpdateRow {
  name: string;
  old: string;
  new: string;
  reason: string;
  repository: string;
}

interface Status {
  status?: string;
  status_msg?: string;
  status_reboot?: string;
  product_target?: string;
  upgrade_major_message?: string;
  upgrade_major_version?: string;
  all_packages?: Record<string, UpdateRow> | UpdateRow[];
  all_sets?: Record<string, UpdateRow> | UpdateRow[];
}

/** A dialog the page shows: its texts are msgids, translated when shown. */
export type Dialog =
  | {
      kind: "inform";
      title: string;
      /** The title is data (a version), not a msgid. */
      literalTitle?: boolean;
      message: string;
      /** The message is trusted HTML (a changelog), shown as markup. */
      html?: boolean;
      /** The message is data, not a msgid. */
      literal?: boolean;
      severity: "info" | "success" | "warning" | "danger" | "primary";
      close: string;
      onClose?: () => void;
    }
  | {
      kind: "list";
      title: string;
      messages: string[];
    }
  | {
      kind: "confirm";
      title: string;
      message: string;
      literal?: boolean;
      /** Bold after the message: the package's name. */
      strong?: string;
      accept: string;
      decline: string;
      onAccept: () => void;
    }
  | { kind: "reboot" };

export interface UpdateList {
  rows: UpdateRow[];
  message: string;
  major: boolean;
}

export interface State {
  shown: number;
  info?: Info;
  /** `info` is this session's last answer, shown while the fresh one is asked for: nothing
   * drawn from it acts (installs, removals, locks, audits) until the fresh one arrives. */
  kept: boolean;
  loading: boolean;
  /** The action's output; `null` when no earlier action left one. */
  log: string | null;
  list?: UpdateList;
  busy: boolean;
  dialog?: Dialog;
  /** The upgrade log was cleared: its menu item goes. */
  logCleared: boolean;
}

const API = "/api/core/firmware/";

/** The page as it opens: the last info answer this session, if any, shown at once. */
export const initial = (shown: number): State => {
  const info = peek<Info>("GET", `${API}info`);
  return {
    shown,
    info,
    kept: info !== undefined,
    loading: false,
    log: "",
    busy: false,
    logCleared: false,
  };
};

const rows = (listed: Status["all_packages"]): UpdateRow[] =>
  listed ? Object.values(listed) : [];

export class Controller {
  private generation = 0;
  private timers = new Set<ReturnType<typeof setTimeout>>();
  private upgradeCheck = false;
  private statusReboot: string | undefined;

  constructor(
    private readonly update: (change: (state: State) => State) => void,
  ) {}

  private set(partial: Partial<State>) {
    this.update((state) => ({ ...state, ...partial }));
  }

  private later(run: () => void, ms: number) {
    const generation = this.generation;
    const timer = setTimeout(() => {
      this.timers.delete(timer);
      if (generation === this.generation) run();
    }, ms);
    this.timers.add(timer);
  }

  /** A request whose answer is dropped once the page has gone. */
  private request<T>(method: "GET" | "POST", action: string): Promise<T> {
    const generation = this.generation;
    return call<T>(
      method,
      API + action,
      method === "POST" ? {} : undefined,
    ).then((found) => {
      if (generation !== this.generation) throw new Error("page gone");
      return found;
    });
  }

  /** document.ready: the packages, then an action already running followed. */
  start(hash: string) {
    this.generation += 1;
    this.packagesInfo(true);
    this.request<{ status?: string }>("GET", "running").then(
      (running) => {
        if (running.status === "busy") {
          this.reattach();
        } else if (hash === "checkupdate") {
          // The dashboard's link: a check, after a moment, unless one started.
          this.later(() => {
            this.request<{ status?: string }>("GET", "running").then(
              (again) => {
                if (again.status !== "busy") this.backend("check");
              },
              () => undefined,
            );
          }, 2000);
        }
      },
      () => undefined,
    );
  }

  stop() {
    this.generation += 1;
    for (const timer of this.timers) clearTimeout(timer);
    this.timers.clear();
  }

  dismiss() {
    this.set({ dialog: undefined });
  }

  show(shown: number) {
    this.set({ shown });
  }

  /** An action already running: its output followed, nothing started. */
  private reattach() {
    this.upgradeCheck = false;
    this.set({ log: "", list: undefined, shown: UPDATES, busy: true });
    this.later(() => this.track(), 500);
  }

  /** backend(): the action started, then followed. */
  backend(type: string) {
    this.upgradeCheck = type === "check";
    this.set({ log: "", list: undefined, shown: UPDATES, busy: true });
    this.request("POST", type).then(
      () => this.later(() => this.track(), 500),
      () => this.later(() => this.track(), 500),
    );
  }

  /** trackStatus(): the action's output until it is done or reboots. */
  private track() {
    this.request<{ status?: string; log?: string }>(
      "GET",
      `upgradestatus?v=${Date.now()}`,
    ).then(
      (found) => {
        if (found.log) this.set({ log: found.log });
        if (found.status === "done") {
          this.set({ busy: false });
          if (this.upgradeCheck) this.updateStatus();
          else this.packagesInfo(true);
        } else if (found.status === "reboot") {
          this.set({ dialog: { kind: "reboot" } });
          this.later(() => this.rebootWait(), 45000);
        } else {
          this.later(() => this.track(), 500);
        }
      },
      // Recovers from passing errors.
      () => this.later(() => this.track(), 1000),
    );
  }

  /** rebootWait(): the GUI asked for until it answers, then opened. */
  private rebootWait() {
    const abort = new AbortController();
    const timeout = setTimeout(() => abort.abort(), 2500);
    fetch("/", { signal: abort.signal }).then(
      (answer) => {
        clearTimeout(timeout);
        if (answer.ok) window.location.href = "/";
        else this.later(() => this.rebootWait(), 2500);
      },
      () => {
        clearTimeout(timeout);
        this.later(() => this.rebootWait(), 2500);
      },
    );
  }

  /** updateStatus(): what the last check found. */
  private updateStatus() {
    this.request<Status>("GET", "status").then(
      (found) => {
        if (found.status === "update") {
          this.statusReboot = found.status_reboot;
          const listed = rows(found.all_packages);
          this.set({
            list: {
              rows: listed,
              message: found.status_msg ?? "",
              major: false,
            },
            shown: UPDATES,
          });
          const target = listed.find(
            (row) => row.name === found.product_target && row.new !== "N/A",
          );
          // 26.7.11: the target's new version as it is, untrimmed.
          if (target) this.changelog(target.new);
          this.packagesInfo(false);
        } else if (found.status === "upgrade") {
          this.statusReboot = found.status_reboot;
          if (found.upgrade_major_message !== "") {
            // Trusted: signed by the project and fetched under the CSRF token.
            this.set({
              dialog: {
                kind: "inform",
                title: "Upgrade instructions",
                message: found.upgrade_major_message ?? "",
                html: true,
                severity: "warning",
                close: "OK",
                onClose: () => this.showUpgrade(found),
              },
            });
          } else {
            this.showUpgrade(found);
          }
          this.packagesInfo(false);
        } else if (found.status === "error" || found.status === "none") {
          this.set({
            dialog: {
              kind: "inform",
              title: "Firmware status",
              message: found.status_msg ?? "",
              literal: true,
              severity: found.status === "error" ? "danger" : "success",
              close: "Close",
            },
          });
          this.packagesInfo(true);
        }
      },
      () => undefined,
    );
  }

  private showUpgrade(found: Status) {
    this.set({
      list: {
        rows: rows(found.all_sets),
        message: found.status_msg ?? "",
        major: true,
      },
      shown: UPDATES,
    });
    this.changelog(found.upgrade_major_version ?? "");
  }

  /** cancel_update(). */
  cancel() {
    this.set({ list: undefined });
  }

  /** upgrade_ui(): a reboot announced first. */
  upgrade(major: boolean) {
    if (!major && this.statusReboot !== "1") {
      this.backend("update");
      return;
    }
    this.set({
      dialog: {
        kind: "confirm",
        title: "Reboot required",
        message: major
          ? "The firewall will download all firmware sets and reboot multiple times for this upgrade. All operating system files and packages will be reinstalled as a consequence. This may take several minutes to complete."
          : "The firewall will reboot directly after this firmware update.",
        accept: "OK",
        decline: "Cancel",
        onAccept: () => this.backend(major ? "upgrade" : "update"),
      },
    });
  }

  /** packagesInfo(): the product, packages, plugins and changelogs. */
  packagesInfo(reset: boolean) {
    this.set({ loading: true });
    this.request<Info>("GET", "info").then(
      (info) => {
        this.set({ info, kept: false, loading: false });
        if (reset) {
          this.request<{ log?: string }>(
            "GET",
            `upgradestatus?v=${Date.now()}`,
          ).then(
            (found) => this.set({ log: found.log ? found.log : null }),
            () => undefined,
          );
          this.set({ list: undefined });
        }
      },
      // A kept answer gives way to the failure rather than stand in for a fresh one.
      () =>
        this.update((state) =>
          state.kept
            ? { ...state, info: undefined, kept: false, loading: false }
            : { ...state, loading: false },
        ),
    );
  }

  details(name: string) {
    this.request<{ details?: string }>("POST", `details/${name}`).then(
      (found) =>
        this.set({
          dialog: {
            kind: "inform",
            title: "Plugin details",
            message:
              found.details ??
              "Sorry, plugin details are currently not available.",
            literal: found.details !== undefined,
            severity: "info",
            close: "Close",
          },
        }),
      () => undefined,
    );
  }

  license(name: string) {
    this.request<{ license?: string }>("POST", `license/${name}`).then(
      (found) =>
        this.set({
          dialog: {
            kind: "inform",
            title: "License details",
            message:
              found.license ??
              "Sorry, the package does not have an associated license file.",
            literal: found.license !== undefined,
            severity: "info",
            close: "Close",
          },
        }),
      () => undefined,
    );
  }

  changelog(version: string) {
    this.request<{ html?: string; version?: string; date?: string }>(
      "POST",
      `changelog/${version}`,
    ).then(
      (found) => {
        if (found.html === undefined) return;
        const title =
          (found.version ?? "") + (found.date ? ` (${found.date})` : "");
        // Trusted: signed by the project and fetched under the CSRF token.
        this.set({
          dialog: {
            kind: "inform",
            title,
            literalTitle: true,
            message: found.html,
            html: true,
            severity: "primary",
            close: "Close",
          },
        });
      },
      () => undefined,
    );
  }

  /** action_may_reboot(): reinstalling a set reboots, so it is asked first. */
  reinstall(name: string) {
    if (name !== "kernel" && name !== "base") {
      this.backend(`reinstall/${name}`);
      return;
    }
    this.set({
      dialog: {
        kind: "confirm",
        title: "Reboot required",
        message: "The firewall will reboot directly after this set reinstall.",
        accept: "OK",
        decline: "Cancel",
        onAccept: () => this.backend(`reinstall/${name}`),
      },
    });
  }

  remove(name: string) {
    this.set({
      dialog: {
        kind: "confirm",
        title: "Confirm removal",
        message: "Do you really want to remove this plugin?",
        strong: name,
        accept: "OK",
        decline: "Cancel",
        onAccept: () => this.backend(`remove/${name}`),
      },
    });
  }

  /** Software from another repository is announced first. */
  install(name: string, repository: string) {
    if (repository === "OPNsense") {
      this.backend(`install/${name}`);
      return;
    }
    this.set({
      dialog: {
        kind: "confirm",
        title: "Third party software",
        message:
          "This software package is provided by an external vendor, for more information contact the author",
        accept: "Install",
        decline: "Cancel",
        onAccept: () => this.backend(`install/${name}`),
      },
    });
  }

  /** The upgrade log, offered to clear. */
  upgradeLog() {
    this.request<{ log?: string }>("POST", "log/0").then(
      (found) => {
        if (found.log === undefined) return;
        this.set({
          dialog: {
            kind: "confirm",
            title: "Upgrade log",
            message: found.log,
            literal: true,
            accept: "Clear",
            decline: "Close",
            onAccept: () => {
              this.request("POST", "log/1").catch(() => undefined);
              this.set({ logCleared: true });
            },
          },
        });
      },
      () => undefined,
    );
  }

  /** A save's messages, as the settings tab shows them. */
  refused(messages: string[]) {
    this.set({ dialog: { kind: "list", title: "Firmware status", messages } });
  }
}
