// views/OPNsense/CaptivePortal/vouchers.volt: Services: Captive Portal: Vouchers. The voucher
// servers (`voucher/list_providers`; without one, the volt's "setup a voucher server first"
// over the page), a server's groups and a group's vouchers (held by the page and searched
// there, as the volt's `ajax: false` grid does). Each refresh of the groups chooses the first, as the volt's
// rebuilt select does. Removing a group, dropping its expired vouchers and expiring the
// selected ones ask first; Create vouchers posts the dialog's choices and saves the answer
// as `<group, lower case>.csv` (username, password, vouchergroup, expirytime, validity).
// Generated passwords go only into that file.
import DeleteIcon from "@mui/icons-material/Delete";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import { useCallback, useEffect, useState } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { localSearch } from "../../grid/local";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { useRequest } from "../../request";

const V = "/api/captiveportal/voucher/";

const text = (value: unknown) =>
  typeof value === "string"
    ? value
    : typeof value === "number" || typeof value === "boolean"
      ? String(value)
      : "";

function grid(t: (text: string) => string): FormGrid {
  const column = (id: string, label: string, formatter?: string) => ({
    "column-id": id,
    label: t(label),
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: String(id === "username"),
    formatter,
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-vouchers",
    fields: [
      column("username", "Voucher"),
      column("starttime", "Valid from", "datetime"),
      column("endtime", "Valid to", "datetime"),
      column("expirytime", "Expires at", "datetime"),
      column("state", "State"),
    ],
  };
}

/** A select of the dialog: its options, the last one the custom value typed beside it. */
interface Choice {
  label: string;
  options: [string, string][];
  custom: string;
  /** The custom value typed (minutes, hours or a count) as what is posted. */
  scale: number;
}

const CHOICES: Record<"validity" | "expiry" | "quantity", Choice> = {
  validity: {
    label: "Validity",
    options: [
      ["14400", "4 hours"],
      ["28800", "8 hours"],
      ["86400", "1 day"],
      ["172800", "2 days"],
      ["259200", "3 days"],
      ["345600", "4 days"],
      ["432000", "5 days"],
      ["518400", "6 days"],
      ["604800", "1 week"],
      ["1209600", "2 weeks"],
    ],
    custom: "Custom (minutes)",
    scale: 60,
  },
  expiry: {
    label: "Expires in",
    options: [
      ["0", "never"],
      ["21600", "6 hours"],
      ["43200", "12 hours"],
      ["86400", "1 day"],
      ["172800", "2 days"],
      ["259200", "3 days"],
      ["345600", "4 days"],
      ["432000", "5 days"],
      ["518400", "6 days"],
      ["604800", "1 week"],
      ["1209600", "2 weeks"],
      ["1814400", "3 weeks"],
      ["2419200", "1 month"],
      ["4838400", "2 months"],
      ["7257600", "3 months"],
    ],
    custom: "Custom (hours)",
    scale: 3600,
  },
  quantity: {
    label: "Number of vouchers",
    options: [
      ["1", "1"],
      ["5", "5"],
      ["10", "10"],
      ["25", "25"],
      ["50", "50"],
      ["100", "100"],
      ["250", "250"],
    ],
    custom: "Custom",
    scale: 1,
  },
};

const CUSTOM = "custom";

/** `$.isNumeric()`. */
const isNumeric = (value: string) =>
  value.trim() !== "" && Number.isFinite(Number(value));

/** moment().format('YYYYMMDDHHmmss'). */
function stamp(now = new Date()): string {
  const two = (value: number) => String(value).padStart(2, "0");
  return `${now.getFullYear()}${two(now.getMonth() + 1)}${two(now.getDate())}${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}`;
}

/** The volt's CSV: each value quoted as it is, a header line first. */
function csv(vouchers: Row[]): string {
  let out = "username,password,vouchergroup,expirytime,validity\n";
  for (const voucher of vouchers) {
    out += ["username", "password", "vouchergroup", "expirytime", "validity"]
      .map((key) => `"${text(voucher[key])}"`)
      .join(",");
    out += "\n";
  }
  return out;
}

function save(content: string, name: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([content], { type: "text/csv" }));
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

function GenerateDialog({
  provider,
  onClose,
  onGenerated,
}: {
  provider: string;
  onClose: () => void;
  onGenerated: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const [picked, setPicked] = useState({
    validity: "14400",
    expiry: "0",
    quantity: "1",
  });
  const [typed, setTyped] = useState({
    validity: "",
    expiry: "",
    quantity: "",
  });
  const [group, setGroup] = useState(stamp);
  const [error, setError] = useState<string>();
  const value = (kind: keyof typeof CHOICES) =>
    picked[kind] === CUSTOM
      ? CHOICES[kind].scale === 1
        ? typed[kind]
        : String(Number(typed[kind]) * CHOICES[kind].scale)
      : picked[kind];
  const generate = async () => {
    setError(undefined);
    const [validity, expirytime, count] = [
      value("validity"),
      value("expiry"),
      value("quantity"),
    ];
    if (!isNumeric(validity) || !isNumeric(count) || !isNumeric(expirytime)) {
      setError(
        t(
          "The validity, expiry time and the quantity of vouchers must be integers.",
        ),
      );
      return;
    }
    const answer = await call<unknown>(
      "POST",
      `${V}generate_vouchers/${provider}/`,
      { count, validity, expirytime, vouchergroup: group },
    );
    const vouchers = Array.isArray(answer)
      ? (answer as Row[])
      : typeof answer === "object" && answer !== null
        ? (Object.values(answer) as Row[]).filter(
            (item) => typeof item === "object" && item !== null,
          )
        : [];
    save(csv(vouchers), `${group.toLowerCase()}.csv`);
    onGenerated();
  };
  return (
    <Dialog fullScreen={phone} open onClose={onClose}>
      <DialogTitle>{t("Generate vouchers")}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          {(Object.keys(CHOICES) as (keyof typeof CHOICES)[]).map((kind) => (
            <Stack key={kind} direction="row" spacing={1}>
              <TextField
                select
                size="small"
                label={t(CHOICES[kind].label)}
                value={picked[kind]}
                slotProps={{ select: { native: true } }}
                onChange={(event) =>
                  setPicked({ ...picked, [kind]: event.target.value })
                }
              >
                {CHOICES[kind].options.map(([option, label]) => (
                  <option key={option} value={option}>
                    {t(label)}
                  </option>
                ))}
                <option value={CUSTOM}>{t(CHOICES[kind].custom)}</option>
              </TextField>
              {picked[kind] === CUSTOM && (
                <TextField
                  size="small"
                  label={t(CHOICES[kind].custom)}
                  value={typed[kind]}
                  onChange={(event) =>
                    setTyped({ ...typed, [kind]: event.target.value })
                  }
                />
              )}
            </Stack>
          ))}
          <TextField
            size="small"
            label={t("Groupname")}
            value={group}
            onChange={(event) => setGroup(event.target.value)}
          />
          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button variant="contained" onClick={() => void generate()}>
          {t("Generate")}
        </Button>
        <Button onClick={onClose}>{t("Close")}</Button>
      </DialogActions>
    </Dialog>
  );
}

/** A question the page asks before acting: its title, message and what Yes does. */
interface Asking {
  title: string;
  message: string;
  yes: () => Promise<void>;
}

export function CaptivePortalVouchers() {
  const t = useTranslations();
  const [providers, setProviders] = useState<string[]>();
  const [provider, setProvider] = useState("");
  const [groups, setGroups] = useState<string[]>([]);
  const [group, setGroup] = useState("");
  const [groupsRead, setGroupsRead] = useState(0);
  const [vouchers, setVouchers] = useState<Row[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [asking, setAsking] = useState<Asking>();
  const [generating, setGenerating] = useState(false);
  const [columns] = useState(() => grid(t));
  useEffect(() => {
    void call<string[]>("GET", `${V}list_providers/`).then(
      (answer) => {
        const found = Array.isArray(answer) ? answer.map(text) : [];
        setProviders(found);
        setProvider(found[0] ?? "");
      },
      () => setProviders([]),
    );
  }, []);
  // The provider's groups, read again after each action as updateVoucherGroupList() does.
  const [groupsRequest, refresh] = useRequest({ provider });
  useEffect(() => {
    const { provider } = groupsRequest;
    if (provider === "") return;
    void call<string[]>("GET", `${V}list_voucher_groups/${provider}/`).then(
      (answer) => {
        const found = Array.isArray(answer) ? answer.map(text) : [];
        setGroups(found);
        setGroup(found[0] ?? "");
        setGroupsRead((count) => count + 1);
      },
      () => undefined,
    );
  }, [groupsRequest]);
  useEffect(() => {
    if (provider === "" || groupsRead === 0) return;
    void call<Row[]>(
      "GET",
      `${V}list_vouchers/${provider}/${encodeURIComponent(group)}/`,
    ).then(
      (answer) => setVouchers(Array.isArray(answer) ? answer : []),
      () => setVouchers([]),
    );
  }, [provider, group, groupsRead]);
  const source = useCallback(
    (request: SearchRequest) => Promise.resolve(localSearch(vouchers, request)),
    [vouchers],
  );
  const onSelect = useCallback((keys: string[]) => setSelected(keys), []);
  const path = `${provider}/${encodeURIComponent(group)}/`;
  if (providers === undefined) return null;
  // Without a server stock alerts over the page, which it still draws.
  const unset = providers.length === 0 && (
    <Alert severity="info">
      {t("Please setup a voucher server first (%sgoto auth servers%s)")
        .split("%s")
        .map((part, index) =>
          index === 1 ? (
            <Link key={part} href="/system_authservers.php">
              {part}
            </Link>
          ) : (
            part
          ),
        )}
    </Alert>
  );
  return (
    <Stack spacing={2}>
      {unset}
      <Stack direction="row" spacing={1} sx={{ justifyContent: "flex-end" }}>
        <TextField
          select
          size="small"
          label={t("Voucher server")}
          value={provider}
          // bootstrap-select's text for an empty select.
          helperText={
            providers.length === 0 ? t("Nothing selected") : undefined
          }
          slotProps={{ select: { native: true } }}
          onChange={(event) => setProvider(event.target.value)}
        >
          {providers.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </TextField>
        <TextField
          select
          size="small"
          label={t("Voucher group")}
          value={group}
          helperText={groups.length === 0 ? t("Nothing selected") : undefined}
          slotProps={{ select: { native: true } }}
          onChange={(event) => setGroup(event.target.value)}
        >
          {groups.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </TextField>
        <IconButton
          aria-label={t("Remove voucher group")}
          title={t("Remove voucher group")}
          disabled={group === ""}
          onClick={() =>
            setAsking({
              title: `${t("Remove voucher group")} "${encodeURIComponent(group)}" @ ${provider}`,
              message: t("All vouchers within this group will be deleted"),
              yes: async () => {
                await call<unknown>(
                  "POST",
                  `${V}drop_voucher_group/${path}`,
                  {},
                );
                refresh();
              },
            })
          }
        >
          <DeleteIcon />
        </IconButton>
      </Stack>
      <ModelGrid
        grid={columns}
        datakey="username"
        source={source}
        onSelect={onSelect}
        endpoints={{ search: "", get: "" }}
      />
      <Stack direction="row" spacing={1}>
        <Button
          variant="outlined"
          endIcon={<DeleteIcon />}
          onClick={() =>
            setAsking({
              title: provider,
              message: t("Expire all selected vouchers?"),
              yes: async () => {
                await Promise.all(
                  selected.map((username) =>
                    call<unknown>("POST", `${V}expire_voucher/${provider}/`, {
                      username,
                    }),
                  ),
                );
                refresh();
              },
            })
          }
        >
          {t("Expire selected vouchers")}
        </Button>
        <Button
          variant="outlined"
          endIcon={<DeleteIcon />}
          disabled={group === ""}
          onClick={() =>
            setAsking({
              title: `${t("Remove expired vouchers")} "${encodeURIComponent(group)}" @ ${provider}`,
              message: t(
                "All expired vouchers within this group will be deleted",
              ),
              yes: async () => {
                await call<unknown>(
                  "POST",
                  `${V}drop_expired_vouchers/${path}`,
                  {},
                );
                refresh();
              },
            })
          }
        >
          {t("Drop expired vouchers")}
        </Button>
        <Button variant="outlined" onClick={() => setGenerating(true)}>
          {t("Create vouchers")}
        </Button>
      </Stack>
      {generating && (
        <GenerateDialog
          provider={provider}
          onClose={() => setGenerating(false)}
          onGenerated={() => {
            setGenerating(false);
            refresh();
          }}
        />
      )}
      <Dialog open={asking !== undefined} onClose={() => setAsking(undefined)}>
        <DialogTitle>{asking?.title}</DialogTitle>
        <DialogContent>{asking?.message}</DialogContent>
        <DialogActions>
          <Button
            onClick={() => {
              const yes = asking?.yes;
              setAsking(undefined);
              void yes?.();
            }}
          >
            {t("Yes")}
          </Button>
          <Button onClick={() => setAsking(undefined)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
