// System pages ported from the PHP GUI.
//
// pages: OPNsense menu URL -> { feature, parts }. Entries here override
//   ui/src/pages.js. A part may be a string (see pages.js) or an object
//   { type, ... }: "form" with { form }, "grid" with { spec }, "read" with
//   { read }, or the name of a component in `parts` below.
// parts: component name -> React component, rendered as <Component {...part} feature={feature} />.
import "./system/system.css";
import { LogView } from "./system/LogView.jsx";
import { Activity, Services, TreeView } from "./system/Diagnostics.jsx";
import { Firmware } from "./system/Firmware.jsx";
import { HaStatus } from "./system/HighAvailability.jsx";
import { ModelForm, ModelGrid } from "./system/ModelUI.jsx";
import { Groups, Privileges, Users } from "./system/Access.jsx";
import { Logging, Snapshots, Tunables } from "./system/Settings.jsx";
import { Authorities, Certificates, Revocation, TrustSettings } from "./system/Trust.jsx";
import { History } from "./system/History.jsx";
import { Reporter } from "./system/Reporter.jsx";
import { AuthServers, AuthTester } from "./system/AuthServers.jsx";
import { Backups } from "./system/Backups.jsx";
import { Defaults } from "./system/Defaults.jsx";
import { Wizard } from "./system/Wizard.jsx";
import { SystemAdministration, SystemGeneral, SystemMiscellaneous } from "./system/Legacy.jsx";
import { GatewayGroups, Gateways, RouteTable, StaticRoutes } from "./system/Routing.jsx";

const log = (scope) => ({ feature: null, parts: [{ type: "systemLog", module: "core", scope }] });

export const pages = {
  "/ui/diagnostics/log/core/audit": log("audit"),
  "/ui/diagnostics/log/core/configd": log("configd"),
  "/ui/diagnostics/log/core/boot": log("boot"),
  "/ui/diagnostics/log/core/system": log("system"),
  "/ui/diagnostics/log/core/lighttpd": log("lighttpd"),
  "/ui/diagnostics/log/core/pkg": log("pkg"),
  "/ui/diagnostics/log/core/gateways": log("gateways"),
  "/ui/diagnostics/log/core/routing": log("routing"),
  "/ui/core/service": { feature: null, parts: [{ type: "systemServices" }] },
  "/ui/diagnostics/activity": { feature: null, parts: [{ type: "systemActivity" }] },
  "/ui/core/firmware#status": { feature: null, parts: [{ type: "systemFirmware", tab: "status" }] },
  "/ui/core/firmware#settings": { feature: null, parts: [{ type: "systemFirmware", tab: "settings" }] },
  "/ui/core/firmware#changelog": { feature: null, parts: [{ type: "systemFirmware", tab: "changelog" }] },
  "/ui/core/firmware#updates": { feature: null, parts: [{ type: "systemFirmware", tab: "updates" }] },
  "/ui/core/firmware#plugins": { feature: null, parts: [{ type: "systemFirmware", tab: "plugins" }] },
  "/ui/core/firmware#packages": { feature: null, parts: [{ type: "systemFirmware", tab: "packages" }] },
  "/crash_reporter.php": { feature: null, parts: [{ type: "systemReporter" }] },
  "/system_authservers.php": { feature: null, parts: [{ type: "systemAuthServers" }] },
  "/diag_authentication.php": { feature: null, parts: [{ type: "systemAuthTester" }] },
  "/diag_backup.php": { feature: null, parts: [{ type: "systemBackups" }] },
  "/ui/core/defaults": { feature: null, parts: [{ type: "systemDefaults" }] },
  "/ui/core/initial_setup": { feature: null, parts: [{ type: "systemWizard" }] },
  "/system_general.php": { feature: null, parts: [{ type: "systemGeneral" }] },
  "/system_advanced_admin.php": { feature: null, parts: [{ type: "systemAdministration" }] },
  "/system_advanced_misc.php": { feature: null, parts: [{ type: "systemMiscellaneous" }] },
  "/ui/core/hasync": {
    feature: null,
    parts: [{ type: "systemModelForm", title: "", get: "/api/core/hasync/get", set: "/api/core/hasync/set", root: "hasync", form: "Core/hasyncSettings", apply: "/api/core/hasync/reconfigure", sortByLabel: ["syncitems"] }],
  },
  "/ui/core/hasync_status": { feature: null, parts: [{ type: "systemHaStatus" }] },
  "/ui/auth/user": { feature: null, parts: [{ type: "systemUsers" }] },
  "/ui/auth/group": { feature: null, parts: [{ type: "systemGroups" }] },
  "/ui/auth/priv": { feature: null, parts: [{ type: "systemPrivileges" }] },
  "/ui/core/tunables": { feature: null, parts: [{ type: "systemTunables" }] },
  "/ui/cron": {
    feature: null,
    soloTab: "Jobs",
    parts: [{
      type: "systemModelGrid",
      search: "/api/cron/settings/search_jobs",
      get: "/api/cron/settings/get_job",
      set: "/api/cron/settings/set_job",
      add: "/api/cron/settings/add_job",
      del: "/api/cron/settings/del_job",
      toggle: "/api/cron/settings/toggle_job",
      recordKey: "job",
      bulk: { del: true, toggle: true },
      form: "Cron/dialogEdit",
      noun: "job",
      apply: "/api/cron/service/reconfigure",
      // ItemController::openAction($uuid): /ui/cron/item/open/<uuid> opens that job's dialog.
      openPath: "/ui/cron/item/open",
    }],
  },
  "/ui/syslog": { feature: null, parts: [{ type: "systemLogging" }] },
  "/ui/core/snapshots": { feature: null, parts: [{ type: "systemSnapshots" }] },
  "/ui/core/backup/history/this": { feature: null, parts: [{ type: "systemHistory" }] },
  "/ui/trust/ca": { feature: null, soloTab: "Certificates", parts: [{ type: "systemAuthorities" }] },
  "/ui/trust/cert": { feature: null, parts: [{ type: "systemCertificates" }] },
  "/ui/trust/settings": { feature: null, parts: [{ type: "systemTrustSettings" }] },
  "/ui/trust/crl": { feature: null, parts: [{ type: "systemRevocation" }] },
  "/ui/routing/configuration": { feature: null, parts: [{ type: "systemGateways" }] },
  "/ui/routing/gateway_groups": { feature: null, parts: [{ type: "systemGatewayGroups" }] },
  "/ui/routes": { feature: null, parts: [{ type: "systemRoutes" }] },
  "/ui/diagnostics/interface/routes": { feature: null, parts: [{ type: "systemRouteTable" }] },
  "/ui/diagnostics/system/memory": {
    feature: null,
    parts: [{ type: "systemTree", tabs: [{ name: "memory", caption: "Memory", endpoint: "/api/diagnostics/system/memory" }] }],
  },
};

export const parts = {
  systemLog: LogView,
  systemServices: Services,
  systemActivity: Activity,
  systemTree: TreeView,
  systemFirmware: Firmware,
  systemHaStatus: HaStatus,
  systemModelForm: ModelForm,
  systemModelGrid: ModelGrid,
  systemGateways: Gateways,
  systemUsers: Users,
  systemHistory: History,
  systemReporter: Reporter,
  systemAuthServers: AuthServers,
  systemAuthTester: AuthTester,
  systemBackups: Backups,
  systemDefaults: Defaults,
  systemWizard: Wizard,
  systemGeneral: SystemGeneral,
  systemAdministration: SystemAdministration,
  systemMiscellaneous: SystemMiscellaneous,
  systemAuthorities: Authorities,
  systemCertificates: Certificates,
  systemTrustSettings: TrustSettings,
  systemRevocation: Revocation,
  systemTunables: Tunables,
  systemLogging: Logging,
  systemSnapshots: Snapshots,
  systemGroups: Groups,
  systemPrivileges: Privileges,
  systemGatewayGroups: GatewayGroups,
  systemRoutes: StaticRoutes,
  systemRouteTable: RouteTable,
};
