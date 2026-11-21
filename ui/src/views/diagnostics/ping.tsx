// views/OPNsense/Diagnostics/ping.volt: Interfaces: Diagnostics: Ping. A ping job set up
// and started from the form; the Jobs tab with each job's counts and its error.
import { useTranslations } from "../../i18n";
import { column, JobsPage } from "./jobs";

export function DiagnosticsPing() {
  const t = useTranslations();
  const small = { width: "6em" };
  return (
    <JobsPage
      form="ping"
      api="/api/diagnostics/ping/"
      labels={{
        tab: t("Ping"),
        remove: t("remove"),
        start: t("(re)start"),
        stop: t("stop"),
      }}
      columns={[
        column("description", t("Description")),
        column("hostname", t("Hostname")),
        column("source_address", t("Source")),
        column("send", t("Send"), small),
        column("received", t("Received"), small),
        column("min", t("Min"), small),
        column("max", t("Max"), small),
        column("avg", t("Avg"), small),
        column("loss", t("loss"), small),
        column("last_error", t("Error")),
      ]}
    />
  );
}
