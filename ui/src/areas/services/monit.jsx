// Services: Monit (views/OPNsense/Monit/index.volt, status.volt).
import { useEffect, useState } from "react";
import { getJson, postJson } from "../../lib/api.js";
import { Skeleton } from "../../components/ui.jsx";
import { MvcForm, MvcGrid, ServiceBar, Tabs, ApplyButton } from "./kit.jsx";

const S = "/api/monit/settings";
const APPLY = "/api/monit/service/reconfigure";

const crud = (noun, toggle = true) => ({
  search: `${S}/search_${noun}`,
  get: `${S}/get_${noun}`,
  set: `${S}/set_${noun}`,
  add: `${S}/add_${noun}`,
  del: `${S}/del_${noun}`,
  ...(toggle ? { toggle: `${S}/toggle_${noun}` } : {}),
});

function General({ onApplied }) {
  const [data, setData] = useState(null);
  useEffect(() => {
    getJson(`${S}/get_general`).then((response) => setData({ monit: { general: response?.monit ?? {} } })).catch(() => setData({ monit: { general: {} } }));
  }, []);
  if (!data) return <section className="panel"><Skeleton rows={6} /></section>;
  return (
    <MvcForm
      data={data}
      set={`${S}/set`}
      root="monit"
      form="Monit/general"
      apply={APPLY}
      mode="apply"
      hide={(values) => (values["general.ssl"] === "1" ? [] : ["general.sslversion", "general.sslverify"])}
      onSaved={(_, applied) => applied && onApplied()}
    />
  );
}

function serviceHide(values) {
  const hidden = new Set(["pidfile", "match", "path", "timeout", "address", "interface"]);
  const show = (...keys) => keys.forEach((key) => hidden.delete(key));
  switch (values.type) {
    case "process":
      if (values.pidfile) show("pidfile");
      else if (values.match) show("match");
      else show("pidfile", "match");
      break;
    case "host":
      show("address");
      break;
    case "network":
      if (values.address) show("address");
      else if (values.interface) show("interface");
      else show("address", "interface");
      break;
    case "system":
      hidden.add("start");
      hidden.add("stop");
      hidden.add("depends");
      break;
    default:
      show("path", "timeout");
  }
  return [...hidden];
}

export function MonitSettings() {
  const [tick, setTick] = useState(0);
  const applied = () => setTick((value) => value + 1);
  return (
    <>
      <ServiceBar module="monit" refreshKey={tick} />
      <Tabs
        keepMounted
        tabs={[
          { id: "general", label: "General Settings", render: () => <General onApplied={applied} /> },
          {
            id: "alerts",
            label: "Alert Settings",
            render: () => (
              <MvcGrid
                api={crud("alert")}
                record="alert"
                form="Monit/alerts"
                noun="alert"
                apply={APPLY}
                columns={[
                  { id: "enabled", label: "Enabled", visible: true, formatter: "rowtoggle" },
                  { id: "recipient", label: "Recipient", visible: true },
                  { id: "noton", label: "Not on", visible: true, formatter: "boolean" },
                  { id: "events", label: "Events", visible: true },
                  { id: "description", label: "Description", visible: true },
                ]}
              />
            ),
          },
          {
            id: "services",
            label: "Service Settings",
            render: () => (
              <MvcGrid
                api={crud("service")}
                record="service"
                form="Monit/services"
                noun="service"
                apply={APPLY}
                hide={serviceHide}
                columns={[
                  { id: "enabled", label: "Enabled", visible: true, formatter: "rowtoggle" },
                  { id: "name", label: "Name", visible: true },
                  { id: "description", label: "Description", visible: true },
                ]}
              />
            ),
          },
          {
            id: "tests",
            label: "Service Tests Settings",
            render: () => (
              <MvcGrid
                api={crud("test", false)}
                record="test"
                form="Monit/tests"
                noun="test"
                apply={APPLY}
                hide={(values) => (values.action === "exec" ? [] : ["path"])}
                columns={[
                  { id: "name", label: "Name", visible: true },
                  { id: "condition", label: "Condition", visible: true },
                  { id: "action", label: "Action", visible: true },
                ]}
              />
            ),
          },
        ]}
      />
      <div className="panel savebar">
        <span>Apply the saved settings to Monit.</span>
        <div className="grow" />
        <ApplyButton url={APPLY} onDone={applied} />
      </div>
    </>
  );
}

export function MonitStatus() {
  const [html, setHtml] = useState(null);
  useEffect(() => {
    postJson("/api/monit/status/get/html")
      // PHP's page decodes entities because its API HTML-escapes JSON for GUI
      // sessions; this API returns the status markup as is, so it is used directly.
      .then((data) => setHtml(String(data?.status ?? "")))
      .catch(() => setHtml(""));
  }, []);
  return (
    <section className="panel">
      {html === null ? <Skeleton rows={6} /> : <div className="services-body services-html" dangerouslySetInnerHTML={{ __html: html }} />}
    </section>
  );
}
