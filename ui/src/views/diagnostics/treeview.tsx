// Diagnostics/SystemController::memoryAction(): the treeview.volt page with one tab,
// Memory, over `diagnostics/system/memory`.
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
