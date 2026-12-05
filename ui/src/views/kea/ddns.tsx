// views/OPNsense/Kea/ddns.volt: Services: Kea DHCP: DDNS Agent. The ddnsSettings form
// (`ddns/get`), every section but manual_config's hidden while it is on, and Apply.
import { KeaSettingsPage, manualConfig } from "./shared";

export function KeaDdns() {
  return (
    <KeaSettingsPage
      form="ddnsSettings"
      api="/api/kea/ddns/"
      shown={manualConfig("ddns")}
    />
  );
}
