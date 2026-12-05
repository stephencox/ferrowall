// views/OPNsense/Core/reboot.volt: Power: Reboot.
import { PowerConfirm } from "./power";

export function CoreReboot() {
  return (
    <PowerConfirm
      action="/api/core/system/reboot"
      wait
      texts={{
        question: "Are you sure you want to reboot the system?",
        title: "Your device is rebooting",
        message: "The system is rebooting now, please wait...",
      }}
    />
  );
}
