// views/OPNsense/Core/dashboard.volt: Lobby › Dashboard, also the signed-in `/` and
// `/index.php`.
import { WidgetManager } from "../../dashboard/WidgetManager";

export function CoreDashboard() {
  return <WidgetManager />;
}
