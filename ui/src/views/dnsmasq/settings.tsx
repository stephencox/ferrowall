// views/OPNsense/Dnsmasq/settings.volt: Services: Dnsmasq DNS & DHCP. Seven tabs by hash:
// General (the form, saved by Apply first) and the Domains, Hosts (with their CSV), DHCP
// ranges, options, boot and tags grids, the ranges, options and boot grouped by interface;
// the "Tags & Interfaces" filter (`get_tag_list`) posted as `tags` by every grid but
// Domains, filling a new item's interface and tag fields; `#hosts?…` opens a new host with
// those values, `#…&search=` searches.
import FilterListIcon from "@mui/icons-material/FilterList";
import FilterListOffIcon from "@mui/icons-material/FilterListOff";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { call } from "../../api";
import { describe, refused } from "../../forms/describe";
import type { Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import type { FieldValue, FormDefinition, FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { CsvImportDialog } from "../../grid/CsvImportDialog";
import { ModelGrid } from "../../grid/ModelGrid";
import type { SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";
import { hashParam } from "../firewall/rules_common";
import { groupedBy, groupHeading } from "../kea/grouped";

const API = "/api/dnsmasq/settings/";

interface TagGroup {
  label: string;
  items: { value: string; label: string }[];
}

/** The grids: the hash, the tab's label, the action name, the dialog form, the dialog's
 * title, and whether it is grouped by interface and takes the filter. */
const GRIDS = [
  [
    "#domains",
    "Domains",
    "domain",
    "dialogDomainOverride",
    "Edit Domain Override",
    false,
    false,
  ],
  [
    "#hosts",
    "Hosts",
    "host",
    "dialogHostOverride",
    "Edit Host Override",
    false,
    true,
  ],
  [
    "#dhcpranges",
    "DHCP ranges",
    "range",
    "dialogDHCPrange",
    "Edit DHCP range",
    true,
    true,
  ],
  [
    "#dhcpoptions",
    "DHCP options",
    "option",
    "dialogDHCPoption",
    "Edit DHCP option",
    true,
    true,
  ],
  [
    "#dhcpboot",
    "DHCP boot",
    "boot",
    "dialogDHCPboot",
    "Edit DHCP boot",
    true,
    true,
  ],
  [
    "#dhcptags",
    "DHCP tags",
    "tag",
    "dialogDHCPtag",
    "Edit DHCP tag",
    false,
    true,
  ],
] as const;

type Kind = (typeof GRIDS)[number][2];

function hashTab(): string {
  return window.location.hash.split(/[?&]/)[0] ?? "";
}

/** `#hosts?…`: a new host's values. */
function hostDefaults(): Record<string, FieldValue> | undefined {
  if (!window.location.hash.startsWith("#hosts?")) return undefined;
  const params = new URLSearchParams(window.location.hash.split("?")[1]);
  const defaults: Record<string, FieldValue> = {};
  const host = params.get("host");
  if (host !== null) defaults["host.host"] = host;
  const ip = params.get("ip");
  if (ip !== null) defaults["host.ip"] = [ip];
  const clientId = params.get("client_id");
  if (clientId !== null) defaults["host.client_id"] = clientId;
  const hwaddr = params.get("hwaddr");
  if (hwaddr !== null) defaults["host.hwaddr"] = [hwaddr];
  return defaults;
}

/** The volt's `headerFormatters`: the interface and tag columns' own titles. */
function relabel(grid: FormGrid, t: (text: string) => string): FormGrid {
  const titles: Record<string, string> = {
    interface: t("Interface"),
    tag: t("Tag"),
    set_tag: t("Tag [set]"),
  };
  return {
    ...grid,
    fields: grid.fields.map((field) =>
      field["column-id"] in titles
        ? { ...field, label: titles[field["column-id"]] ?? field.label }
        : field,
    ),
  };
}

function useGrid(kind: Kind, dialog: string) {
  const form = useForm("OPNsense", "Dnsmasq", dialog);
  const grid = useFormGrid("OPNsense", "Dnsmasq", dialog, kind);
  return { form, grid };
}

export function DnsmasqSettings() {
  const general = useForm("OPNsense", "Dnsmasq", "general");
  const loaded = {
    domain: useGrid("domain", "dialogDomainOverride"),
    host: useGrid("host", "dialogHostOverride"),
    range: useGrid("range", "dialogDHCPrange"),
    option: useGrid("option", "dialogDHCPoption"),
    boot: useGrid("boot", "dialogDHCPboot"),
    tag: useGrid("tag", "dialogDHCPtag"),
  };
  const all = [
    general,
    ...Object.values(loaded).flatMap(({ form, grid }) => [form, grid]),
  ];
  const failed = all.find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (all.some((found) => !found)) return <LinearProgress />;
  const ready = Object.fromEntries(
    Object.entries(loaded).map(([kind, { form, grid }]) => [
      kind,
      { dialog: form as FormDefinition, grid: grid as FormGrid },
    ]),
  ) as Record<Kind, { dialog: FormDefinition; grid: FormGrid }>;
  return <SettingsTabs general={general as FormDefinition} grids={ready} />;
}

function SettingsTabs({
  general,
  grids,
}: {
  general: FormDefinition;
  grids: Record<Kind, { dialog: FormDefinition; grid: FormGrid }>;
}) {
  const t = useTranslations();
  const tabs: [string, string][] = [
    ["#general", t("General")],
    ...GRIDS.map(([hash, label]) => [hash, t(label)] as [string, string]),
  ];
  const known = (hash: string) => tabs.some(([tab]) => tab === hash);
  const [tab, setTab] = useState(() =>
    known(hashTab()) ? hashTab() : "#general",
  );
  const [adding] = useState(hostDefaults);
  const [phrase] = useState(() => hashParam("search"));
  const [tagList, setTagList] = useState<Record<string, TagGroup>>({});
  const tagGroups = Object.values(tagList);
  const [selected, setSelected] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  const [importing, setImporting] = useState(false);
  const [applied, setApplied] = useState(0);
  const [applying, setApplying] = useState(false);
  const [warning, setWarning] = useState<string>();
  const form = useModelForm(general, `${API}get`, `${API}set`);
  // Made once: a new grid object on each render would search again.
  const titled = useMemo(
    () =>
      Object.fromEntries(
        Object.entries(grids).map(([kind, { grid }]) => [
          kind,
          relabel(grid, t),
        ]),
      ) as Record<Kind, FormGrid>,
    [grids, t],
  );
  useEffect(() => {
    void call<Record<string, TagGroup>>("GET", `${API}get_tag_list`).then(
      (answer) => setTagList(answer),
      () => undefined,
    );
  }, []);
  useEffect(() => {
    const follow = () => {
      if (known(hashTab())) setTab(hashTab());
    };
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  });
  const choose = (hash: string) => {
    setTab(hash);
    window.history.pushState(null, "", hash);
  };
  // Stable while the choice is: a new handler would search again.
  const withTags = useCallback(
    (request: SearchRequest): Record<string, unknown> =>
      selected.length > 0 ? { ...request, tags: selected } : { ...request },
    [selected],
  );
  const filter = (next: string[]) => {
    setSelected(next);
    setReload((count) => count + 1);
  };
  const apply = async () => {
    setWarning(undefined);
    setApplying(true);
    try {
      if (await form.save()) {
        setWarning(
          refused(
            await call<unknown>("POST", "/api/dnsmasq/service/reconfigure", {}),
          ),
        );
        setApplied((count) => count + 1);
      }
    } catch (error: unknown) {
      setWarning(describe(error));
    } finally {
      setApplying(false);
    }
  };
  // The dialogs' style classes: DHCPv4 or DHCPv6 by the range's start, router advertisement
  // fields with an RA mode, set or match fields by the option's type.
  const shown: Shown = (item, values) => {
    if ("children" in item) return true;
    const style = String(item.style || "");
    const start = String(values["range.start_addr"] ?? "");
    const raMode = values["range.ra_mode"];
    const type = String(values["option.type"] ?? "");
    const rules: [string, boolean][] = [
      ["style_dhcpv4", !start.includes(":")],
      ["style_dhcpv6", start.includes(":")],
      [
        "style_ra",
        Array.isArray(raMode)
          ? raMode.length > 0
          : String(raMode ?? "").trim() !== "",
      ],
      ["style_set", type === "set"],
      ["style_match", type === "match"],
    ];
    return rules.every(
      ([name, visible]) => !style.split(/\s+/).includes(name) || visible,
    );
  };
  // A new item's interface and tag fields take the filter's choice.
  // A new item's interface and tag fields take the filter's choice, as stock's
  // `selectpicker('val', selectedTags)` does: each select keeps only its own options (the
  // interfaces, or the tags), and a single select the last of them in its order.
  const filled = (kind: Kind): Record<string, FieldValue> | undefined => {
    if (kind === "host" && adding) return adding;
    if (selected.length === 0) return undefined;
    const fields: Partial<
      Record<Kind, [string, "interfaces" | "tags", boolean][]>
    > = {
      host: [["set_tag", "tags", false]],
      range: [
        ["interface", "interfaces", false],
        ["set_tag", "tags", false],
      ],
      option: [
        ["interface", "interfaces", false],
        ["tag", "tags", true],
      ],
      boot: [
        ["interface", "interfaces", false],
        ["tag", "tags", true],
      ],
    };
    const presets: Record<string, FieldValue> = {};
    for (const [field, group, multiple] of fields[kind] ?? []) {
      const own = (tagList[group]?.items ?? [])
        .map((item) => item.value)
        .filter((value) => selected.includes(value));
      if (own.length === 0) continue;
      presets[`${kind}.${field}`] = multiple
        ? own
        : (own[own.length - 1] ?? "");
    }
    return presets;
  };
  const filterBox = (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      <IconButton
        size="small"
        aria-label={t("Clear Selection")}
        title={t("Clear Selection")}
        onClick={() => filter([])}
      >
        {selected.length > 0 ? (
          <FilterListOffIcon fontSize="small" color="success" />
        ) : (
          <FilterListIcon fontSize="small" />
        )}
      </IconButton>
      <TextField
        select
        size="small"
        label={t("Tags & Interfaces")}
        value={selected}
        sx={{ width: 200 }}
        slotProps={{
          select: { multiple: true, native: true },
          inputLabel: { shrink: true },
        }}
        onChange={(event) => {
          const select = event.target as unknown as HTMLSelectElement;
          filter([...select.selectedOptions].map((option) => option.value));
        }}
      >
        {tagGroups.map((group) => (
          <optgroup key={group.label} label={group.label}>
            {group.items.map((item) => (
              <option key={item.value} value={item.value}>
                {item.label}
              </option>
            ))}
          </optgroup>
        ))}
      </TextField>
    </Stack>
  );
  const gridFor = (entry: (typeof GRIDS)[number]): ReactNode => {
    const [, , kind, , title, grouped, filtered] = entry;
    const { dialog } = grids[kind];
    return (
      <Stack spacing={1}>
        {filtered && filterBox}
        <ModelGrid
          grid={titled[kind]}
          dialog={dialog}
          title={t(title)}
          endpoints={{
            search: `${API}search_${kind}`,
            get: `${API}get_${kind}/`,
            set: `${API}set_${kind}/`,
            add: `${API}add_${kind}/`,
            del: `${API}del_${kind}/`,
          }}
          shown={shown}
          initialPhrase={phrase}
          reload={reload}
          requestHandler={filtered ? withTags : undefined}
          startAdding={kind === "host" && adding !== undefined}
          addDefaults={filled(kind)}
          onSaved={
            kind === "host"
              ? () => window.history.replaceState(null, "", "#hosts")
              : undefined
          }
          rows={grouped ? (rows) => groupedBy("%interface", rows) : undefined}
          groupRow={grouped ? (row) => groupHeading(row, t("Any")) : undefined}
          actions={
            kind === "host" ? (
              <>
                <Button size="small" onClick={() => setImporting(true)}>
                  {t("Import csv")}
                </Button>
                <Button
                  size="small"
                  component="a"
                  href={`${API}download_hosts`}
                  target="_blank"
                >
                  {t("Export as csv")}
                </Button>
              </>
            ) : undefined
          }
        />
      </Stack>
    );
  };
  const current = GRIDS.find(([hash]) => hash === tab);
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="dnsmasq" refresh={applied} />
      </Stack>
      <Tabs value={tab} onChange={(_, value: string) => choose(value)}>
        {tabs.map(([hash, label]) => (
          <Tab key={hash} value={hash} label={label} />
        ))}
      </Tabs>
      <Box sx={{ display: tab === "#general" ? "block" : "none" }}>
        <Paper variant="outlined" sx={{ p: 2 }}>
          <Stack spacing={3}>{form.body}</Stack>
        </Paper>
      </Box>
      {current && <Box key={tab}>{gridFor(current)}</Box>}
      <CsvImportDialog
        open={importing}
        title={t("Import hosts")}
        endpoint={`${API}upload_hosts`}
        onClose={() => setImporting(false)}
        onDone={() => setReload((count) => count + 1)}
      />
      {warning && <Alert severity="warning">{warning}</Alert>}
      <Box>
        <Button
          variant="contained"
          disabled={applying || form.busy}
          onClick={() => void apply()}
        >
          {t("Apply")}
        </Button>
      </Box>
    </Stack>
  );
}
