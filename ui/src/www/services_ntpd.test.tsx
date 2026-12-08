import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  legacyRecording,
  postedForm,
  stubFetch,
  type Sent,
} from "../test/recorded";
import { ServicesNtpd } from "./services_ntpd";
import { ServicesNtpdGps } from "./services_ntpd_gps";
import { ServicesNtpdPps } from "./services_ntpd_pps";

// The ferrowall GETs of the NTP lab (ntp_lab.xml), as the server answers them.
const GENERAL = {
  pconfig: {
    clientmode: "",
    clockstats: "on",
    interface: ["lan"],
    kod: "",
    leapsec: "#$\t3676924800\n#@\t3928521600\n2272060800\t10\t# 1 Jan 1972\n",
    limited: "1",
    logpeer: "on",
    logsys: "on",
    loopstats: "on",
    maxclock: "10",
    nomodify: "1",
    nopeer: "",
    query: "",
    noserve: "on",
    notrap: "",
    orphan: "12",
    peerstats: "on",
    statsgraph: "on",
    noquery: true,
    custom_options: "tos minsane 1",
    timeservers_host: ["192.0.2.123", "198.51.100.123", "0.lab.pool.ntp.org"],
    timeservers_noselect: ["198.51.100.123"],
    timeservers_prefer: ["192.0.2.123"],
    timeservers_iburst: ["192.0.2.123", "198.51.100.123"],
    timeservers_ispool: ["0.lab.pool.ntp.org"],
  },
  interfaces: [["lan", "LAN"]],
};

const GPS = {
  pconfig: {
    port: null,
    type: "U-Blox",
    speed: null,
    nmea: "5",
    fudge1: null,
    fudge2: "0.400",
    stratum: "1",
    prefer: null,
    noselect: null,
    flag1: "on",
    flag2: null,
    flag3: "on",
    flag4: null,
    subsec: null,
    refid: "LGPS",
    initcmd: "$PUBX,40,GGA,1,1,1,1,0,0*5A\n$PUBX,40,ZDA,1,1,1,1,0,0*44\n",
  },
  serialports: ["cuau0"],
};

const PPS = {
  pconfig: {
    port: null,
    fudge1: "0.125",
    stratum: "2",
    flag2: "on",
    flag3: null,
    flag4: null,
    refid: "LPPS",
  },
  serialports: ["cuau0"],
};

function serve(page: string, data: unknown) {
  return stubFetch(({ url, method }) => {
    if (url === page && method === "GET")
      return new Response(JSON.stringify(data), { status: 200 });
    if (url === page && method === "POST")
      return new Response(
        JSON.stringify({ result: "saved", failed_steps: [] }),
        {
          status: 200,
        },
      );
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], page: string) =>
  sent
    .filter(({ url, method }) => url === page && method === "POST")
    .map(({ body }) => JSON.parse(body ?? "{}") as Record<string, unknown>);

const sorted = (form: Record<string, unknown>) =>
  Object.fromEntries(
    Object.entries(form).sort(([a], [b]) => a.localeCompare(b)),
  );

test("an unchanged General save posts what the stock form posted", async () => {
  const page = "/ferrowall/www/services_ntpd.php";
  const sent = serve(page, GENERAL);
  render(<ServicesNtpd />);
  expect(await screen.findByDisplayValue("198.51.100.123")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, page)).toHaveLength(1));
  const stock = postedForm(
    legacyRecording("ntpd_general_unchanged_save_writes_nothing_new").posted,
  );
  expect(sorted(posted(sent, page)[0] ?? {})).toEqual(sorted(stock));
});

test("a server row is cleared, removed or added as the stock rows are", async () => {
  const page = "/ferrowall/www/services_ntpd.php";
  const sent = serve(page, GENERAL);
  render(<ServicesNtpd />);
  expect(await screen.findByDisplayValue("198.51.100.123")).toBeVisible();
  const removes = screen.getAllByRole("button", { name: "Remove server" });
  await userEvent.click(removes[1] as HTMLElement);
  expect(screen.queryByDisplayValue("198.51.100.123")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Add server" }));
  const hosts = screen.getAllByRole("textbox", { name: "Network" });
  await userEvent.type(hosts[hosts.length - 1] as HTMLElement, "192.0.2.124");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, page)).toHaveLength(1));
  const form = posted(sent, page)[0] ?? {};
  expect(form.timeservers_host).toEqual([
    "192.0.2.123",
    "0.lab.pool.ntp.org",
    "192.0.2.124",
  ]);
  expect(form.timeservers_iburst).toEqual(["192.0.2.123"]);
  expect(form.timeservers_noselect).toBeUndefined();
});

test("an edited pool row posts its host as loaded under ispool, as stock's hidden input", async () => {
  const page = "/ferrowall/www/services_ntpd.php";
  const sent = serve(page, GENERAL);
  render(<ServicesNtpd />);
  const pool = await screen.findByDisplayValue("0.lab.pool.ntp.org");
  await userEvent.clear(pool);
  await userEvent.type(pool, "time.example.com");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, page)).toHaveLength(1));
  const form = posted(sent, page)[0] ?? {};
  expect(form.timeservers_host).toEqual([
    "192.0.2.123",
    "198.51.100.123",
    "time.example.com",
  ]);
  // The disabled box posts nothing; the hidden input the host the row was drawn with.
  expect(form.timeservers_ispool).toEqual(["0.lab.pool.ntp.org"]);
});

test("a leap-second file is posted as its text", async () => {
  const page = "/ferrowall/www/services_ntpd.php";
  const sent = serve(page, GENERAL);
  render(<ServicesNtpd />);
  expect(await screen.findByDisplayValue("198.51.100.123")).toBeVisible();
  const row = screen.getByText("Leap seconds").closest("tr");
  if (!row) throw new Error("no leap seconds row");
  await userEvent.click(within(row).getByRole("button", { name: "Advanced" }));
  const file = new File(["#$\t1\n"], "leap-seconds.list", {
    type: "text/plain",
  });
  await userEvent.upload(screen.getByLabelText("Leap second file"), file);
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, page)).toHaveLength(1));
  expect(posted(sent, page)[0]?.leapfile).toBe("#$\t1\n");
});

test("an unchanged GPS save posts what the stock form posted", async () => {
  const page = "/ferrowall/www/services_ntpd_gps.php";
  const sent = serve(page, GPS);
  render(<ServicesNtpdGps />);
  expect(await screen.findByDisplayValue("LGPS")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, page)).toHaveLength(1));
  const stock = postedForm(legacyRecording("ntpd_gps_unchanged").posted);
  expect(sorted(posted(sent, page)[0] ?? {})).toEqual(sorted(stock));
});

test("choosing a GPS type loads its defaults as the stock page does", async () => {
  const page = "/ferrowall/www/services_ntpd_gps.php";
  serve(page, GPS);
  render(<ServicesNtpdGps />);
  expect(await screen.findByDisplayValue("LGPS")).toBeVisible();
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "GPS" }),
    "Garmin",
  );
  expect(screen.getByRole("textbox", { name: "Fudge time 2" })).toHaveValue(
    "0.600",
  );
  expect(screen.getByRole("textbox", { name: "Reference ID" })).toHaveValue("");
  const init = screen.getByText("GPS Initialization").closest("tr");
  if (!init) throw new Error("no initialization row");
  await userEvent.click(within(init).getByRole("button", { name: "Advanced" }));
  expect(
    screen.getByRole("textbox", { name: "GPS initialization" }),
  ).toHaveValue(
    // A textarea shows its lines with LF, as a browser does.
    "$PGRMC,,,,,,,,,,3,,2,8*5E\n$PGRMC1,,1,,,,,,W,,,,,,,*30\n$PGRMO,,3*74\n$PGRMO,GPRMC,1*3D\n$PGRMO,GPGGA,1*20\n$PGRMO,GPGLL,1*26\n",
  );
});

test("an unchanged PPS save posts what the stock form posted", async () => {
  const page = "/ferrowall/www/services_ntpd_pps.php";
  const sent = serve(page, PPS);
  render(<ServicesNtpdPps />);
  expect(await screen.findByDisplayValue("LPPS")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, page)).toHaveLength(1));
  const stock = postedForm(legacyRecording("ntpd_pps_unchanged").posted);
  expect(sorted(posted(sent, page)[0] ?? {})).toEqual(sorted(stock));
});

test("without a chosen interface the select says All (recommended), as bootstrap-select's title", async () => {
  const page = "/ferrowall/www/services_ntpd.php";
  serve(page, { ...GENERAL, pconfig: { ...GENERAL.pconfig, interface: [] } });
  render(<ServicesNtpd />);
  expect(await screen.findByText("All (recommended)")).toBeVisible();
});

test("a chosen interface hides All (recommended)", async () => {
  const page = "/ferrowall/www/services_ntpd.php";
  serve(page, GENERAL);
  render(<ServicesNtpd />);
  expect(await screen.findByDisplayValue("198.51.100.123")).toBeVisible();
  expect(screen.queryByText("All (recommended)")).toBeNull();
});
