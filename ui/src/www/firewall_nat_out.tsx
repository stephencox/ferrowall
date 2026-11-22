// www/firewall_nat_out.php and www/firewall_nat_out_edit.php: Firewall: NAT: Outbound, the
// legacy outbound rules, over /ferrowall/www/. The list: the mode and its Save, the apply box
// while the NAT is dirty, the manual rules (for manual and hybrid mode) with the stock
// category filter, their toggles, moves, bulk enable, disable and delete, and the automatic
// rules for automatic and hybrid mode. The editor: the stock form's fields, the source,
// destination and translation as address and mask (masks as hook_ipv4v6() sets them), the
// ports only for the protocols that have them, and the categories as the stock token field
// takes them, a new one typed in.
import AddIcon from "@mui/icons-material/Add";
import CheckBoxIcon from "@mui/icons-material/CheckBox";
import CheckBoxOutlineBlankIcon from "@mui/icons-material/CheckBoxOutlineBlank";
import CircleIcon from "@mui/icons-material/Circle";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import DeleteIcon from "@mui/icons-material/Delete";
import EditIcon from "@mui/icons-material/Edit";
import ListIcon from "@mui/icons-material/List";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import WestIcon from "@mui/icons-material/West";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Chip from "@mui/material/Chip";
import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Radio from "@mui/material/Radio";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableFooter from "@mui/material/TableFooter";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import {
  useCallback,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
  type ReactNode,
} from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { navigate } from "../navigation";
import {
  ApplyBox,
  loadedMask,
  NetworkPicker,
  PortPicker,
  type Answer,
  type Pair,
} from "./firewall_scrub";
import { InputErrors } from "./InputErrors";
import {
  CheckRow,
  Row,
  Section,
  Select,
  text,
  ticked,
  type Form,
} from "./interfaces/common";
import { Confirm, PageLink } from "./links";

const LIST = "/ferrowall/www/firewall_nat_out.php";
const EDIT = "/ferrowall/www/firewall_nat_out_edit.php";
const LIST_PAGE = "/firewall_nat_out.php";
const EDIT_PAGE = "/firewall_nat_out_edit.php";
const CATEGORIES = "/api/firewall/category/search_item/1";
const SELECTED = "firewall.selected.categories";

interface Cell {
  kind: "alias" | "text";
  label: string;
  value?: string;
  title?: string;
  not?: boolean;
  protocol?: string;
}

interface Rule {
  id: number;
  disabled: boolean;
  muted: boolean;
  category: string;
  interface: string;
  source: Cell;
  sourceport: Cell;
  destination: Cell;
  dstport: Cell;
  nat_address: string;
  nat_address_cell: Cell;
  nat_port: string;
  static_port: string;
  descr: string;
}

interface ListData {
  mode: string;
  dirty: boolean;
  rules: Rule[];
  automatic: { sources: string; uplinks: string[] } | null;
}

/** An alias summary (`<strong>` description, `<br/>` between items) as a plain title. */
const plain = (summary: string) =>
  summary
    .replace(/<br\s*\/?>/g, "\n")
    .replace(/<[^>]+>/g, "")
    .trim();

/** The page's `<I>NO NAT</I>`, the one markup it shows as such. */
const shown = (label: string): ReactNode =>
  label === "<I>NO NAT</I>" ? <i>NO NAT</i> : label;

function CellView({ cell }: { cell: Cell }) {
  const t = useTranslations();
  return (
    <>
      {cell.not ? "!" : ""}
      {cell.protocol ?? ""}
      {cell.kind === "alias" ? (
        <>
          <span title={plain(cell.title ?? "")}>{shown(cell.label)} </span>
          <IconButton
            component={Link}
            href={`/ui/firewall/alias/index/${cell.value ?? ""}`}
            size="small"
            aria-label={t("edit alias")}
            title={t("edit alias")}
          >
            <ListIcon fontSize="small" />
          </IconButton>
        </>
      ) : (
        shown(cell.label)
      )}
    </>
  );
}

interface Category {
  name: string;
  color: string;
}

const MODES: [string, string, string][] = [
  [
    "automatic",
    "Automatic outbound NAT rule generation",
    "(no manual rules can be used)",
  ],
  [
    "hybrid",
    "Hybrid outbound NAT rule generation",
    "(automatically generated rules are applied after manual rules)",
  ],
  [
    "advanced",
    "Manual outbound NAT rule generation",
    "(no automatic rules are being generated)",
  ],
  [
    "disabled",
    "Disable outbound NAT rule generation",
    "(outbound NAT is disabled)",
  ],
];

function readSelected(): string[] {
  try {
    const stored = window.sessionStorage.getItem(SELECTED);
    return stored ? stored.split(",") : [];
  } catch {
    return [];
  }
}

function storeSelected(selected: string[]) {
  try {
    window.sessionStorage.setItem(SELECTED, selected.join(","));
  } catch {
    // Storage may be refused (a private window); the filter still works for this page.
  }
}

export function FirewallNatOut() {
  const t = useTranslations();
  const [data, setData] = useState<ListData>();
  const [mode, setMode] = useState("");
  const [selected, setSelected] = useState<number[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [filter, setFilter] = useState<string[]>(readSelected);
  const [deleting, setDeleting] = useState<number | "x">();
  const [failure, setFailure] = useState<string>();
  const filterId = useId();

  const load = useCallback(() => {
    call<ListData>("GET", LIST).then(
      (found) => {
        setData(found);
        setMode(found.mode);
        setSelected([]);
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  useEffect(load, [load]);
  useEffect(() => {
    call<{ rows?: Category[] }>("GET", CATEGORIES).then(
      (found) => setCategories(found.rows ?? []),
      () => setCategories([]),
    );
  }, []);

  const send = async (body: Record<string, unknown>) => {
    setFailure(undefined);
    try {
      const answer = await call<Answer>("POST", LIST, body);
      if (answer.location) navigate(answer.location);
      load();
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  const act = (action: string, id?: number) =>
    send({
      act: action,
      id: id === undefined ? "" : String(id),
      rule: selected.map(String),
    });

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const manual = data.mode === "advanced" || data.mode === "hybrid";
  const ignored = data.mode === "disabled" || data.mode === "automatic";
  const colors = new Map(
    categories
      .filter((category) => category.color !== "")
      .map((category) => [category.name, category.color]),
  );
  const noCategory = categories[0]?.name;
  const visible = (rule: Rule) =>
    filter.length === 0 ||
    rule.category
      .split(",")
      .some(
        (name) =>
          filter.includes(name) ||
          (name === "" &&
            noCategory !== undefined &&
            filter.includes(noCategory)),
      );
  const choose = (id: number, on: boolean) =>
    setSelected((current) =>
      on ? [...current, id] : current.filter((other) => other !== id),
    );

  return (
    <Stack spacing={2}>
      {data.dirty && (
        <ApplyBox
          message={`${t("The NAT configuration has been changed.")}<br />${t(
            "You must apply the changes in order for them to take effect.",
          )}`}
          onApply={() => void send({ apply: "Apply changes" })}
        />
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper variant="outlined">
        <Table size="small">
          <TableHead>
            <TableRow>
              <TableCell component="th" colSpan={4}>
                {t("Mode")}
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {[0, 2].map((at) => (
              <TableRow key={at}>
                {MODES.slice(at, at + 2).map(([value, first, second]) => (
                  <ModeChoice
                    key={value}
                    value={value}
                    checked={mode === value}
                    onChange={setMode}
                    first={t(first)}
                    second={t(second)}
                  />
                ))}
              </TableRow>
            ))}
            <TableRow>
              <TableCell colSpan={4}>
                <Button
                  variant="contained"
                  onClick={() => void send({ mode, save: "Save" })}
                >
                  {t("Save")}
                </Button>
              </TableCell>
            </TableRow>
          </TableBody>
        </Table>
      </Paper>
      {manual && (
        <Paper variant="outlined">
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell component="th" colSpan={12}>
                  <Box
                    sx={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                    }}
                  >
                    {t("Manual rules")}
                    {categories.length > 0 && (
                      <FormControl size="small" sx={{ minWidth: 200 }}>
                        <InputLabel shrink htmlFor={filterId}>
                          {t("Select category")}
                        </InputLabel>
                        <NativeSelect
                          value={filter}
                          onChange={(event: ChangeEvent<HTMLSelectElement>) => {
                            const chosen = [
                              ...event.target.selectedOptions,
                            ].map((option) => option.value);
                            setFilter(chosen);
                            storeSelected(chosen);
                          }}
                          input={
                            <OutlinedInput
                              label={t("Select category")}
                              notched
                            />
                          }
                          inputProps={{ id: filterId, multiple: true }}
                        >
                          {categories.map((category) => (
                            <option key={category.name} value={category.name}>
                              {category.name}
                            </option>
                          ))}
                        </NativeSelect>
                      </FormControl>
                    )}
                  </Box>
                </TableCell>
              </TableRow>
              <TableRow>
                <TableCell component="th">
                  <Checkbox
                    size="small"
                    slotProps={{ input: { "aria-label": t("Select all") } }}
                    checked={
                      data.rules.length > 0 &&
                      selected.length === data.rules.filter(visible).length
                    }
                    onChange={(event) =>
                      setSelected(
                        event.target.checked
                          ? data.rules.filter(visible).map((rule) => rule.id)
                          : [],
                      )
                    }
                  />
                </TableCell>
                <TableCell component="th" />
                {[
                  "Interface",
                  "Source",
                  "Source Port",
                  "Destination",
                  "Destination Port",
                  "NAT Address",
                  "NAT Port",
                  "Static Port",
                  "Description",
                ].map((heading) => (
                  <TableCell component="th" key={heading}>
                    {t(heading)}
                  </TableCell>
                ))}
                <TableCell component="th" sx={{ whiteSpace: "nowrap" }}>
                  <PageLink
                    href={EDIT_PAGE}
                    label={t("Add")}
                    icon={<AddIcon fontSize="small" />}
                  />
                  {data.rules.length > 0 && (
                    <>
                      <Bulk
                        label={t("Move selected rules to end")}
                        onClick={() => void act("move", data.rules.length)}
                        icon={<WestIcon fontSize="small" />}
                      />
                      <Bulk
                        label={t("Delete selected")}
                        onClick={() => setDeleting("x")}
                        icon={<DeleteIcon fontSize="small" />}
                      />
                      <Bulk
                        label={t("Enable selected")}
                        onClick={() => void act("toggle_enable")}
                        icon={<CheckBoxIcon fontSize="small" />}
                      />
                      <Bulk
                        label={t("Disable selected")}
                        onClick={() => void act("toggle_disable")}
                        icon={<CheckBoxOutlineBlankIcon fontSize="small" />}
                      />
                    </>
                  )}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {data.rules.filter(visible).map((rule) => (
                <TableRow
                  key={rule.id}
                  sx={rule.muted ? { "& td": { color: "text.disabled" } } : {}}
                  onDoubleClick={() =>
                    navigate(`${EDIT_PAGE}?id=${String(rule.id)}`)
                  }
                >
                  <TableCell>
                    <Checkbox
                      size="small"
                      slotProps={{ input: { "aria-label": t("Select") } }}
                      checked={selected.includes(rule.id)}
                      onChange={(event) =>
                        choose(rule.id, event.target.checked)
                      }
                    />
                  </TableCell>
                  <TableCell>
                    {ignored ? (
                      <PlayArrowIcon
                        fontSize="small"
                        color="disabled"
                        titleAccess={t("All manual rules are being ignored")}
                      />
                    ) : (
                      <IconButton
                        size="small"
                        aria-label={rule.disabled ? t("Enable") : t("Disable")}
                        title={rule.disabled ? t("Enable") : t("Disable")}
                        onClick={() => void act("toggle", rule.id)}
                      >
                        <PlayArrowIcon
                          fontSize="small"
                          color={rule.disabled ? "disabled" : "success"}
                        />
                      </IconButton>
                    )}
                  </TableCell>
                  <TableCell>{rule.interface}</TableCell>
                  {[
                    rule.source,
                    rule.sourceport,
                    rule.destination,
                    rule.dstport,
                    rule.nat_address_cell,
                  ].map((cell, at) => (
                    <TableCell key={String(at)}>
                      <CellView cell={cell} />
                    </TableCell>
                  ))}
                  <TableCell>{rule.nat_port}</TableCell>
                  <TableCell>{rule.static_port}</TableCell>
                  <TableCell>
                    {rule.descr}{" "}
                    {rule.category
                      .split(",")
                      .filter((name) => colors.has(name))
                      .map((name) => (
                        <CircleIcon
                          key={name}
                          titleAccess={name}
                          sx={{
                            fontSize: 10,
                            color: `#${colors.get(name) ?? ""}`,
                          }}
                        />
                      ))}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: "nowrap" }}>
                    <Bulk
                      label={t("Move selected rules before this rule")}
                      onClick={() => void act("move", rule.id)}
                      icon={<WestIcon fontSize="small" />}
                    />
                    <PageLink
                      href={`${EDIT_PAGE}?id=${String(rule.id)}`}
                      label={t("Edit")}
                      icon={<EditIcon fontSize="small" />}
                    />
                    <Bulk
                      label={t("Delete")}
                      onClick={() => setDeleting(rule.id)}
                      icon={<DeleteIcon fontSize="small" />}
                    />
                    <PageLink
                      href={`${EDIT_PAGE}?dup=${String(rule.id)}`}
                      label={t("Clone")}
                      icon={<ContentCopyIcon fontSize="small" />}
                    />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <TableCell>
                  <PlayArrowIcon fontSize="small" color="success" />
                </TableCell>
                <TableCell colSpan={11}>{t("Enabled rule")}</TableCell>
              </TableRow>
              <TableRow>
                <TableCell>
                  <PlayArrowIcon fontSize="small" color="disabled" />
                </TableCell>
                <TableCell colSpan={11}>{t("Disabled rule")}</TableCell>
              </TableRow>
            </TableFooter>
          </Table>
        </Paper>
      )}
      {data.automatic && (
        <Paper variant="outlined">
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell component="th" colSpan={11}>
                  {t("Automatic rules")}
                </TableCell>
              </TableRow>
              <TableRow>
                <TableCell component="th" />
                <TableCell component="th" />
                {[
                  "Interface",
                  "Source Networks",
                  "Source Port",
                  "Destination",
                  "Destination Port",
                  "NAT Address",
                  "NAT Port",
                  "Static Port",
                  "Description",
                ].map((heading) => (
                  <TableCell component="th" key={heading}>
                    {t(heading)}
                  </TableCell>
                ))}
              </TableRow>
            </TableHead>
            <TableBody>
              {data.automatic.uplinks.flatMap((uplink) =>
                [
                  ["500", "YES", "Auto created rule for ISAKMP"],
                  ["*", "NO", "Auto created rule"],
                ].map(([port = "", fixed = "", descr = ""]) => (
                  <TableRow key={`${uplink}:${descr}`}>
                    <TableCell />
                    <TableCell>
                      <PlayArrowIcon
                        fontSize="small"
                        color="success"
                        titleAccess={t("automatic outbound nat")}
                      />
                    </TableCell>
                    <TableCell>{uplink}</TableCell>
                    <TableCell>{data.automatic?.sources}</TableCell>
                    <TableCell>*</TableCell>
                    <TableCell>*</TableCell>
                    <TableCell>{port}</TableCell>
                    <TableCell>{uplink}</TableCell>
                    <TableCell>*</TableCell>
                    <TableCell>{t(fixed)}</TableCell>
                    <TableCell>{t(descr)}</TableCell>
                  </TableRow>
                )),
              )}
            </TableBody>
          </Table>
        </Paper>
      )}
      {deleting !== undefined && (
        <Confirm
          title={`${t("Nat")} ${t("Outbound")}`}
          question={
            deleting === "x"
              ? t("Do you really want to delete the selected rules?")
              : t("Do you really want to delete this rule?")
          }
          onNo={() => setDeleting(undefined)}
          onYes={() => {
            const target = deleting;
            setDeleting(undefined);
            void (target === "x" ? act("del_x") : act("del", target));
          }}
        />
      )}
    </Stack>
  );
}

function Bulk({
  label,
  onClick,
  icon,
}: {
  label: string;
  onClick: () => void;
  icon: ReactNode;
}) {
  return (
    <IconButton size="small" aria-label={label} title={label} onClick={onClick}>
      {icon}
    </IconButton>
  );
}

function ModeChoice({
  value,
  checked,
  onChange,
  first,
  second,
}: {
  value: string;
  checked: boolean;
  onChange: (value: string) => void;
  first: string;
  second: string;
}) {
  const id = useId();
  return (
    <>
      <TableCell sx={{ width: 40 }}>
        <Radio
          id={id}
          checked={checked}
          onChange={() => onChange(value)}
          value={value}
          name="mode"
        />
      </TableCell>
      <TableCell>
        <label htmlFor={id}>
          <strong>
            {first}
            <br />
            {second}
          </strong>
        </label>
      </TableCell>
    </>
  );
}

interface Choices {
  interfaces: Pair[];
  protocols: string[];
  network_aliases: string[];
  networks: Pair[];
  port_aliases: string[];
  wkports: Pair[];
  targets: Pair[];
  categories: string[];
}

interface Stamp {
  time: string;
  username: string;
}

interface EditData {
  id: number | null;
  after: number | null;
  pconfig: Form;
  created: Stamp | null;
  updated: Stamp | null;
  choices: Choices;
}

/** The stock token field: the chosen categories, any typed in added with Enter. */
function Categories({
  chosen,
  known,
  onChange,
}: {
  chosen: string[];
  known: string[];
  onChange: (chosen: string[]) => void;
}) {
  const t = useTranslations();
  const [typed, setTyped] = useState("");
  const listId = useId();
  const add = () => {
    const name = typed.trim();
    if (name && !chosen.includes(name)) onChange([...chosen, name]);
    setTyped("");
  };
  return (
    <Stack spacing={1}>
      <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap" }}>
        {chosen.map((name) => (
          <Chip
            key={name}
            label={name}
            size="small"
            onDelete={() => onChange(chosen.filter((other) => other !== name))}
          />
        ))}
      </Box>
      <TextField
        size="small"
        label={t("Category")}
        value={typed}
        onChange={(event) => setTyped(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            add();
          }
        }}
        onBlur={add}
        slotProps={{ htmlInput: { list: listId } }}
      />
      <datalist id={listId}>
        {known.map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
    </Stack>
  );
}

const POOLS: Pair[] = [
  ["", "Default"],
  ["round-robin", "Round Robin"],
  ["round-robin sticky-address", "Round Robin with Sticky Address"],
  ["random", "Random"],
  ["random sticky-address", "Random with Sticky Address"],
  ["source-hash", "Source Hash"],
  ["bitmask", "Bitmask"],
];

/** The editor's form as the stock page posts it. */
export function natOutPosted(
  form: Form,
  id: number | null,
  after: number | null,
) {
  const body: Record<string, unknown> = {};
  const ports = ["any", "tcp", "udp", "tcp/udp"].includes(text(form.protocol));
  const boxes: Record<string, string> = {
    disabled: "yes",
    nonat: "yes",
    source_not: "yes",
    destination_not: "yes",
    log: "yes",
    staticnatport: "yes",
    nosync: "yes",
  };
  for (const name of [
    "disabled",
    "nonat",
    "interface",
    "ipprotocol",
    "protocol",
    "source_not",
    "source",
    "source_subnet",
    "sourceport",
    "destination_not",
    "destination",
    "destination_subnet",
    "dstport",
    "targetip",
    "targetip_subnet",
    "log",
    "natport",
    "staticnatport",
    "poolopts",
    "poolopts_sourcehashkey",
    "tag",
    "tagged",
    "nosync",
    "descr",
  ]) {
    // The stock script disables the port fields for other protocols.
    if (
      !ports &&
      ["sourceport", "dstport", "natport", "staticnatport"].includes(name)
    )
      continue;
    const box = boxes[name];
    if (box !== undefined) {
      if (ticked(form[name])) body[name] = box;
    } else body[name] = text(form[name]);
  }
  const categories = Array.isArray(form.category)
    ? (form.category as unknown[]).map(text)
    : [];
  if (categories.length > 0) body.category = categories;
  body.Submit = "Save";
  if (id !== null) body.id = String(id);
  body.after = after === null ? "" : String(after);
  return body;
}

export function FirewallNatOutEdit() {
  const t = useTranslations();
  const [data, setData] = useState<EditData>();
  const [form, setForm] = useState<Form>({});
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    call<EditData>("GET", `${EDIT}${window.location.search}`).then(
      (found) => {
        setData(found);
        const shownForm = { ...found.pconfig };
        for (const [name, mask] of [
          ["source", "source_subnet"],
          ["destination", "destination_subnet"],
          ["targetip", "targetip_subnet"],
        ] as const)
          shownForm[mask] = loadedMask(
            text(shownForm[name]),
            text(shownForm[mask]),
          ).mask;
        setForm(shownForm);
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const onChange = (key: string, value: unknown) =>
    setForm((current) => ({ ...current, [key]: value }));
  const choices = data.choices;
  const ports = ["any", "tcp", "udp", "tcp/udp"].includes(text(form.protocol));
  const networks: [string | null, Pair[]][] = [
    [t("Aliases"), choices.network_aliases.map((alias) => [alias, alias])],
    [t("Networks"), choices.networks],
  ];
  const save = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<Answer>(
        "POST",
        EDIT,
        natOutPosted(form, data.id, data.after),
      );
      if (answer.result === "failed") {
        setErrors(answer.input_errors ?? []);
        window.scrollTo(0, 0);
      } else navigate(answer.location ?? LIST_PAGE);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  const field = (name: string, label: string, help?: string) => (
    <Row title={label}>
      <TextField
        size="small"
        label={label}
        value={text(form[name])}
        onChange={(event) => onChange(name, event.target.value)}
      />
      {help && <div>{help}</div>}
    </Row>
  );

  return (
    <Stack spacing={2}>
      {errors && <InputErrors errors={errors} />}
      {failure && <Alert severity="error">{failure}</Alert>}
      {busy && <LinearProgress />}
      <Section
        title={t("Edit Advanced Outbound NAT entry")}
        aside={<small>{t("full help")}</small>}
      >
        <CheckRow
          form={form}
          onChange={onChange}
          name="disabled"
          title={t("Disabled")}
          label={t("Disable this rule")}
          help={t(
            "Set this option to disable this rule without removing it from the list.",
          )}
        />
        <CheckRow
          form={form}
          onChange={onChange}
          name="nonat"
          title={t("Do not NAT")}
          label=""
        />
        <Row title={t("Interface")}>
          <Select
            label={t("Interface")}
            value={text(form.interface)}
            options={choices.interfaces}
            onChange={(value) => onChange("interface", value)}
          />
        </Row>
        <Row title={t("TCP/IP Version")}>
          <Select
            label={t("TCP/IP Version")}
            value={text(form.ipprotocol)}
            options={[
              ["inet", "IPv4"],
              ["inet6", "IPv6"],
            ]}
            onChange={(value) => onChange("ipprotocol", value)}
          />
        </Row>
        <Row title={t("Protocol")}>
          <Select
            label={t("Protocol")}
            value={text(form.protocol)}
            options={choices.protocols.map((protocol) => [
              protocol.toLowerCase(),
              protocol,
            ])}
            onChange={(value) => onChange("protocol", value)}
          />
        </Row>
        <CheckRow
          form={form}
          onChange={onChange}
          name="source_not"
          title={t("Source invert")}
          label=""
          help={t("Use this option to invert the sense of the match.")}
        />
        <Row title={t("Source address")}>
          <NetworkPicker
            form={form}
            onChange={onChange}
            name="source"
            mask="source_subnet"
            label={t("Source")}
            addressLabel={t("Source address")}
            groups={networks}
          />
        </Row>
        <Row title={t("Source port")}>
          <PortPicker
            form={form}
            onChange={onChange}
            name="sourceport"
            label={t("Source port")}
            aliases={choices.port_aliases}
            wkports={choices.wkports}
            disabled={!ports}
          />
        </Row>
        <CheckRow
          form={form}
          onChange={onChange}
          name="destination_not"
          title={t("Destination invert")}
          label=""
          help={t("Use this option to invert the sense of the match.")}
        />
        <Row title={t("Destination address")}>
          <NetworkPicker
            form={form}
            onChange={onChange}
            name="destination"
            mask="destination_subnet"
            label={t("Destination")}
            addressLabel={t("Destination address")}
            groups={networks}
          />
        </Row>
        <Row title={t("Destination port")}>
          <PortPicker
            form={form}
            onChange={onChange}
            name="dstport"
            label={t("Destination port")}
            aliases={choices.port_aliases}
            wkports={choices.wkports}
            disabled={!ports}
          />
        </Row>
        <Row title={t("Translation / target")}>
          <NetworkPicker
            form={form}
            onChange={onChange}
            name="targetip"
            mask="targetip_subnet"
            label={t("Translation / target")}
            addressLabel={t("Translation address")}
            before={[["", t("Interface address")]]}
            groups={[[null, choices.targets]]}
          />
        </Row>
        <CheckRow
          form={form}
          onChange={onChange}
          name="log"
          title={t("Log")}
          label=""
        />
        <Row title={`${t("Translation")} / ${t("port:")}`}>
          <TextField
            size="small"
            label={t("port:")}
            value={text(form.natport)}
            disabled={!ports}
            onChange={(event) => onChange("natport", event.target.value)}
          />
          <div>{t("Enter the source port for the outbound NAT mapping.")}</div>
        </Row>
        <CheckRow
          form={form}
          onChange={onChange}
          name="staticnatport"
          title={t("Static-port:")}
          label=""
        />
        <Row title={t("Pool Options:")}>
          <Select
            label={t("Pool Options:")}
            value={text(form.poolopts)}
            options={POOLS.map(([value, label]) => [value, t(label)])}
            onChange={(value) => onChange("poolopts", value)}
          />
        </Row>
        {field("poolopts_sourcehashkey", t("Source Hash Key"))}
        {field("tag", t("Set local tag"))}
        {field("tagged", t("Match local tag"))}
        <CheckRow
          form={form}
          onChange={onChange}
          name="nosync"
          title={t("No XMLRPC Sync")}
          label=""
        />
        <Row title={t("Category")}>
          <Categories
            chosen={
              Array.isArray(form.category)
                ? (form.category as unknown[]).map(text)
                : []
            }
            known={choices.categories}
            onChange={(chosen) => onChange("category", chosen)}
          />
        </Row>
        {field("descr", t("Description"))}
      </Section>
      <Paper variant="outlined">
        <Table size="small">
          <TableBody>
            {(data.created ?? data.updated) && (
              <TableRow>
                <TableCell colSpan={2}>
                  <strong>{t("Rule Information")}</strong>
                </TableCell>
              </TableRow>
            )}
            {data.created && (
              <Row title={t("Created")}>
                {`${data.created.time} (${data.created.username})`}
              </Row>
            )}
            {data.updated && (
              <Row title={t("Updated")}>
                {`${data.updated.time} (${data.updated.username})`}
              </Row>
            )}
            <Row title="">
              <Box sx={{ display: "flex", gap: 1 }}>
                <Button
                  variant="contained"
                  disabled={busy}
                  onClick={() => void save()}
                >
                  {t("Save")}
                </Button>
                <Button variant="outlined" onClick={() => navigate(LIST_PAGE)}>
                  {t("Cancel")}
                </Button>
              </Box>
            </Row>
          </TableBody>
        </Table>
      </Paper>
    </Stack>
  );
}
