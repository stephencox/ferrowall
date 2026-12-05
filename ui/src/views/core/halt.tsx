// views/OPNsense/Core/halt.volt: Power: Power Off.
import { PowerConfirm } from "./power";

export function CoreHalt() {
  return (
    <PowerConfirm
      action="/api/core/system/halt"
      wait={false}
      texts={{
        question: "Are you sure you want to power off the system?",
        title: "Your device is powering off",
        message: "The system is powering off now.",
      }}
    />
  );
}
