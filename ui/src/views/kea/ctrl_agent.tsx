// views/OPNsense/Kea/ctrl_agent.volt: Services: Kea DHCP: Control Agent. The agentSettings
// form (`ctrl_agent/get`) and Apply: saved, then `kea/service/reconfigure`.
import { KeaSettingsPage } from "./shared";

export function KeaCtrlAgent() {
  return <KeaSettingsPage form="agentSettings" api="/api/kea/ctrl_agent/" />;
}
