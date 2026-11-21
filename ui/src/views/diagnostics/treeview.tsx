// The treeview.volt pages: Diagnostics/SystemController::memoryAction() with its one tab,
// Memory, over `diagnostics/system/memory`, InterfaceController::netstatAction() and
// FirewallController::statisticsAction().
import { useTranslations } from "../../i18n";
import { TreeView } from "../../tree/TreeView";

export function DiagnosticsMemory({ tab }: { tab: string }) {
  const t = useTranslations();
  return (
    <TreeView
      tab={tab}
      defaultTab="memory"
      tabs={[
        {
          name: "memory",
          caption: t("Memory"),
          endpoint: "/api/diagnostics/system/memory",
        },
      ]}
    />
  );
}

/** Diagnostics/InterfaceController::netstatAction(): treeview.volt with its six tabs,
 * Interfaces shown first. */
export function DiagnosticsNetstat({ tab }: { tab: string }) {
  const t = useTranslations();
  const api = "/api/diagnostics/interface/";
  return (
    <TreeView
      tab={tab}
      defaultTab="interfaces"
      tabs={[
        {
          name: "bpf",
          caption: t("Bpf"),
          endpoint: `${api}get_bpf_statistics`,
        },
        {
          name: "interfaces",
          caption: t("Interfaces"),
          endpoint: `${api}get_interface_statistics`,
        },
        {
          name: "memory",
          caption: t("Memory"),
          endpoint: `${api}get_memory_statistics`,
        },
        {
          name: "netisr",
          caption: t("Netisr"),
          endpoint: `${api}get_netisr_statistics`,
        },
        {
          name: "protocol",
          caption: t("Protocol"),
          endpoint: `${api}get_protocol_statistics`,
        },
        {
          name: "sockets",
          caption: t("Sockets"),
          endpoint: `${api}get_socket_statistics`,
        },
      ]}
    />
  );
}

/** Diagnostics/FirewallController::statisticsAction(): treeview.volt with pf's five
 * `filter diag info` sections, info first. */
export function DiagnosticsFwStatistics({ tab }: { tab: string }) {
  const t = useTranslations();
  const api = "/api/diagnostics/firewall/pf_statistics/";
  return (
    <TreeView
      tab={tab}
      defaultTab="info"
      tabs={["info", "memory", "timeouts", "interfaces", "rules"].map(
        (name) => ({ name, caption: t(name), endpoint: `${api}${name}` }),
      )}
    />
  );
}
