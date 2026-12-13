// views/OPNsense/Diagnostics/packetcapture.volt: Interfaces: Diagnostics: Packet Capture.
// A capture set up and started from the form; the Jobs tab with each capture's download
// and its packets in three levels of detail (`view`), each address's vendor and addresses
// (`mac_info`) shown on hovering it, every packet with that address marked.
import CloudDownloadIcon from "@mui/icons-material/CloudDownload";
import DescriptionIcon from "@mui/icons-material/Description";
import InsertDriveFileIcon from "@mui/icons-material/InsertDriveFile";
import InsertDriveFileOutlinedIcon from "@mui/icons-material/InsertDriveFileOutlined";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Tooltip from "@mui/material/Tooltip";
import { useState } from "react";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { ListTable } from "../../table/ListTable";
import { keyer } from "../../unique";
import { column, JobCommand, JobsPage, text } from "./jobs";

const API = "/api/diagnostics/packet_capture/";

interface Packet {
  timestamp?: string;
  esrc?: string;
  edst?: string;
  raw?: string;
  fam?: string;
}

type Captured = Record<string, { name?: string; rows?: Packet[] }>;

interface MacInfo {
  status?: string;
  org?: string;
  [family: string]: unknown;
}

/** An address in the capture: on hovering it, what configd knows of it (asked once), and
 * every packet with it marked. */
function MacField({
  mac,
  family,
  info,
  marked,
  onHover,
}: {
  mac: string;
  family: string;
  info: MacInfo | undefined;
  marked: boolean;
  onHover: (mac: string | undefined) => void;
}) {
  const addresses =
    info && Array.isArray(info[family]) ? (info[family] as unknown[]) : [];
  const title =
    info?.status === "ok" ? (
      <>
        <strong>{text(info.org)}</strong>
        {addresses.map((address) => (
          <div key={text(address)}>{text(address)}</div>
        ))}
      </>
    ) : (
      ""
    );
  return (
    <Tooltip title={title}>
      <Box
        component="span"
        onMouseEnter={() => onHover(mac)}
        onMouseLeave={() => onHover(undefined)}
        sx={marked ? { bgcolor: "action.selected" } : undefined}
      >
        {mac}
      </Box>
    </Tooltip>
  );
}

function Capture({ captured }: { captured: Captured }) {
  const t = useTranslations();
  const [infos, setInfos] = useState<Record<string, MacInfo>>({});
  const [hovered, setHovered] = useState<string>();
  const hover = (mac: string | undefined) => {
    setHovered(mac);
    if (mac === undefined || mac in infos) return;
    setInfos((known) => ({ ...known, [mac]: {} }));
    void call<MacInfo>("GET", `${API}mac_info/${mac}`).then((info) =>
      setInfos((known) => ({ ...known, [mac]: info })),
    );
  };
  const mac = (value: unknown, family: string) => (
    <MacField
      mac={text(value)}
      family={family}
      info={infos[text(value)]}
      marked={hovered === text(value)}
      onHover={hover}
    />
  );
  // A packet is its interface, its time and its contents.
  const packetKey = keyer();
  // Stock's body is monospace and keeps the output's spaces; the output breaks anywhere.
  const body = { whiteSpace: "pre-wrap", fontFamily: "monospace" } as const;
  const packets = Object.entries(captured).flatMap(([device, data]) =>
    (data.rows ?? []).map((line) => ({ device, name: data.name, line })),
  );
  return (
    <ListTable
      size="small"
      bodyProps={{ sx: body }}
      rows={packets}
      rowKey={({ device, line }) =>
        packetKey(`${device} ${text(line.timestamp)} ${text(line.raw)}`)
      }
      columns={[
        {
          id: "interface",
          header: t("Interface"),
          cell: ({ device, name }) => (
            <>
              <span>{text(name)}</span>
              <br />
              <small>{device}</small>
            </>
          ),
        },
        {
          id: "timestamp",
          header: t("Timestamp"),
          cell: ({ line }) => {
            const [date, time] = text(line.timestamp).split("T");
            return (
              <>
                {date}
                {time !== undefined && (
                  <>
                    <br />
                    {time}
                  </>
                )}
              </>
            );
          },
        },
        {
          id: "src",
          header: t("SRC"),
          card: "labelled",
          cell: ({ line }) => mac(line.esrc, text(line.fam)),
        },
        {
          id: "dst",
          header: t("DST"),
          card: "labelled",
          cell: ({ line }) => mac(line.edst, text(line.fam)),
        },
        {
          id: "output",
          header: t("output"),
          cellProps: { sx: { wordBreak: "break-word" } },
          card: "title",
          cell: ({ line }) => <code>{decodeEntities(text(line.raw))}</code>,
        },
      ]}
    />
  );
}

export function DiagnosticsPacketCapture() {
  const t = useTranslations();
  const phone = usePhone();
  const [captured, setCaptured] = useState<Captured>();
  const view = async (id: string, detail: string) => {
    const found = await call<{ interfaces?: Captured }>(
      "GET",
      `${API}view/${id}/${detail}`,
    );
    if (found.interfaces !== undefined) setCaptured(found.interfaces);
  };
  return (
    <>
      <JobsPage
        form="packetcapture"
        api={API}
        labels={{
          tab: t("Capture"),
          remove: t("remove capture"),
          start: t("(re)start capture"),
          stop: t("stop capture"),
        }}
        columns={[column("description", t("Description"))]}
        extraCommands={(row) => {
          const id = text(row.id);
          return (
            <>
              <JobCommand
                label={t("download capture")}
                icon={<CloudDownloadIcon fontSize="small" />}
                onClick={() => window.location.assign(`${API}download/${id}`)}
              />
              <JobCommand
                label={t("view capture (high detail)")}
                icon={<InsertDriveFileIcon fontSize="small" />}
                onClick={() => void view(id, "high")}
              />
              <JobCommand
                label={t("view capture (medium detail)")}
                icon={<DescriptionIcon fontSize="small" />}
                onClick={() => void view(id, "medium")}
              />
              <JobCommand
                label={t("view capture")}
                icon={<InsertDriveFileOutlinedIcon fontSize="small" />}
                onClick={() => void view(id, "normal")}
              />
            </>
          );
        }}
      />
      <Dialog
        fullScreen={phone}
        open={captured !== undefined}
        onClose={() => setCaptured(undefined)}
        maxWidth="xl"
        fullWidth
      >
        <DialogTitle>
          <strong>{t("View capture")}</strong>
        </DialogTitle>
        <DialogContent>
          {captured && <Capture captured={captured} />}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCaptured(undefined)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
