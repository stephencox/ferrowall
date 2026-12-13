// firmware.volt's Settings tab: fillOptions() (the mirrors, flavours and release types, each
// list with a "(custom)" entry after its first), the advanced rows and help, and the save.
import HelpIcon from "@mui/icons-material/Info";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import NativeSelect from "@mui/material/NativeSelect";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../../../api";
import { describe } from "../../../forms/describe";
import { decodeEntities } from "../../../html";
import { useTranslations } from "../../../i18n";
import { useRequest } from "../../../request";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  STICKY_SAVE,
  stackedLabel,
} from "../../../table/stack";

interface Options {
  mirrors: Record<string, string> | unknown[];
  flavours: Record<string, string> | unknown[];
  families: Record<string, string> | unknown[];
}

interface Settings {
  mirror: string;
  flavour: string;
  type: string;
  subscription: string;
  reboot: string;
  aux: string;
}

/** The "(custom)" entry, told apart from a listed key that has the same value. */
const CUSTOM = "\u0000custom";

const entries = (listed: Options["mirrors"]): [string, string][] =>
  Array.isArray(listed)
    ? []
    : Object.entries(listed).map(([key, value]) => [
        key,
        decodeEntities(value),
      ]);

/** A select's entries: the first listed, then "(custom)", then the rest. */
function withCustom(listed: [string, string][]): [string, string][] {
  const [first, ...rest] = listed;
  return [...(first ? [first] : []), [CUSTOM, "(custom)"], ...rest];
}

/** The entry `value` selects: its own, else "(custom)". */
const chosen = (listed: [string, string][], value: string) =>
  listed.some(([key]) => key === value) ? value : CUSTOM;

interface Form {
  mirrorChoice: string;
  mirror: string;
  flavourChoice: string;
  flavour: string;
  type: string;
  subscription: string;
  reboot: boolean;
  aux: boolean;
}

function form(options: Options, settings: Settings): Form {
  return {
    mirrorChoice: chosen(entries(options.mirrors), settings.mirror),
    mirror: settings.mirror,
    flavourChoice: chosen(entries(options.flavours), settings.flavour),
    flavour: settings.flavour,
    type: settings.type,
    subscription: settings.subscription,
    reboot: settings.reboot === "1",
    aux: settings.aux === "1",
  };
}

function Help({ shown, text }: { shown: boolean; text: string }) {
  return shown ? (
    <Typography variant="body2" color="text.secondary">
      {text}
    </Typography>
  ) : null;
}

/** fillOptions(), at page load as the stock page runs it: the settings and their state. */
export function useSettings() {
  const [loaded, setLoaded] = useState<{
    options: Options;
    settings: Settings;
  }>();
  const [current, setCurrent] = useState<Form>();
  const [failure, setFailure] = useState<string>();
  const [advanced, setAdvanced] = useState<boolean>();
  // The two reads, asked again on `reload()`.
  const [request, reload] = useRequest({
    options: "/api/core/firmware/get_options",
    settings: "/api/core/firmware/get",
  });
  useEffect(() => {
    let live = true;
    void (async () => {
      try {
        const options = await call<Options>("GET", request.options);
        const got = await call<{ firmware: Settings }>("GET", request.settings);
        if (!live) return;
        setLoaded({ options, settings: got.firmware });
        setCurrent(form(options, got.firmware));
        const settings = got.firmware;
        // Advanced mode shows itself when an advanced setting is in use.
        if (
          settings.flavour !== "" ||
          settings.reboot === "1" ||
          settings.aux === "1"
        )
          setAdvanced(true);
      } catch (error: unknown) {
        if (live) setFailure(describe(error));
      }
    })();
    return () => {
      live = false;
    };
  }, [request]);
  return {
    loaded,
    current,
    setCurrent,
    failure,
    advanced,
    setAdvanced,
    reload,
  };
}

export function SettingsTab({
  settings,
  onSaving,
  onSaved,
  onRefused,
}: {
  settings: ReturnType<typeof useSettings>;
  onSaving: (saving: boolean) => void;
  onSaved: () => void;
  onRefused: (messages: string[]) => void;
}) {
  const t = useTranslations();
  const { loaded, current, setCurrent, failure, advanced, setAdvanced } =
    settings;
  const [fullHelp, setFullHelp] = useState(false);
  const [help, setHelp] = useState<Record<string, boolean>>({});
  if (!loaded || !current)
    return failure ? <Typography color="error">{failure}</Typography> : null;
  const mirrors = withCustom(entries(loaded.options.mirrors));
  const flavours = withCustom(entries(loaded.options.flavours));
  const families = entries(loaded.options.families);
  const showHelp = (name: string) => fullHelp || help[name] === true;
  const helpButton = (name: string) => (
    <IconButton
      size="small"
      aria-label={t("full help")}
      onClick={() => setHelp({ ...help, [name]: !help[name] })}
    >
      <HelpIcon fontSize="small" />
    </IconButton>
  );
  const select = (
    label: string,
    value: string,
    listed: [string, string][],
    change: (value: string) => void,
  ) => (
    <NativeSelect
      value={value}
      onChange={(event) => change(event.target.value)}
      inputProps={{ "aria-label": label }}
    >
      {listed.map(([key, description]) => (
        <option key={key} value={key}>
          {description}
        </option>
      ))}
    </NativeSelect>
  );
  const row = (
    title: ReactNode,
    body: ReactNode,
    key: string,
    sticky = false,
  ) => (
    <TableRow
      key={key}
      sx={sticky ? { ...STACKED_ROW, ...STICKY_SAVE } : STACKED_ROW}
    >
      <TableCell sx={stackedLabel("150px")}>{title}</TableCell>
      <TableCell sx={STACKED_CELL}>{body}</TableCell>
    </TableRow>
  );
  const save = async () => {
    onSaving(true);
    try {
      const saved = await call<{ status?: string; status_msg?: string[] }>(
        "POST",
        "/api/core/firmware/set",
        {
          firmware: {
            mirror: current.mirror,
            flavour: current.flavour,
            type: current.type,
            reboot: current.reboot ? "1" : "0",
            aux: current.aux ? "1" : "0",
            subscription: current.subscription,
          },
        },
      );
      if (saved.status === "ok") onSaved();
      else onRefused(saved.status_msg ?? []);
    } catch (error: unknown) {
      onRefused([describe(error)]);
    } finally {
      onSaving(false);
    }
  };
  return (
    <Table sx={STACKED_TABLE} size="small">
      <TableBody sx={STACKED_BODY}>
        <TableRow sx={STACKED_ROW}>
          <TableCell sx={STACKED_CELL}>
            <FormControlLabel
              label={t("advanced mode")}
              control={
                <Checkbox
                  checked={advanced === true}
                  onChange={(event) => setAdvanced(event.target.checked)}
                />
              }
            />
          </TableCell>
          <TableCell sx={[STACKED_CELL, { textAlign: "right" }]}>
            <FormControlLabel
              label={t("full help")}
              control={
                <Checkbox
                  checked={fullHelp}
                  onChange={(event) => setFullHelp(event.target.checked)}
                />
              }
            />
          </TableCell>
        </TableRow>
        {row(
          <>
            {helpButton("mirror")} {t("Mirror")}
          </>,
          <Stack spacing={1}>
            {select(t("Mirror"), current.mirrorChoice, mirrors, (choice) =>
              setCurrent({
                ...current,
                mirrorChoice: choice,
                mirror: choice === CUSTOM ? loaded.settings.mirror : choice,
              }),
            )}
            {current.mirrorChoice === CUSTOM && (
              <TextField
                size="small"
                value={current.mirror}
                onChange={(event) =>
                  setCurrent({ ...current, mirror: event.target.value })
                }
                slotProps={{ htmlInput: { "aria-label": t("Mirror") } }}
              />
            )}
            <Help
              shown={showHelp("mirror")}
              text={t("Select an alternate firmware mirror.")}
            />
          </Stack>,
          "mirror",
        )}
        {advanced === true &&
          row(
            <>
              {helpButton("flavour")} {t("Flavour")}
            </>,
            <Stack spacing={1}>
              {select(t("Flavour"), current.flavourChoice, flavours, (choice) =>
                setCurrent({
                  ...current,
                  flavourChoice: choice,
                  flavour: choice === CUSTOM ? loaded.settings.flavour : choice,
                }),
              )}
              {current.flavourChoice === CUSTOM && (
                <TextField
                  size="small"
                  value={current.flavour}
                  onChange={(event) =>
                    setCurrent({ ...current, flavour: event.target.value })
                  }
                  slotProps={{ htmlInput: { "aria-label": t("Flavour") } }}
                />
              )}
              <Help
                shown={showHelp("flavour")}
                text={t("Select an alternate firmware flavour.")}
              />
            </Stack>,
            "flavour",
          )}
        {row(
          <>
            {helpButton("type")} {t("Type")}
          </>,
          <Stack spacing={1}>
            {select(t("Type"), current.type, families, (type) =>
              setCurrent({ ...current, type }),
            )}
            <Help
              shown={showHelp("type")}
              text={t("Select the release type.")}
            />
          </Stack>,
          "type",
        )}
        {row(
          <>
            {helpButton("subscription")} {t("Subscription")}
          </>,
          <Stack spacing={1}>
            <TextField
              size="small"
              value={current.subscription}
              onChange={(event) =>
                setCurrent({ ...current, subscription: event.target.value })
              }
              slotProps={{ htmlInput: { "aria-label": t("Subscription") } }}
            />
            <Help
              shown={showHelp("subscription")}
              text={t("Provide subscription key.")}
            />
          </Stack>,
          "subscription",
        )}
        {advanced === true &&
          row(
            t("Reboot"),
            <FormControlLabel
              label={t("Always reboot after a successful update")}
              control={
                <Checkbox
                  checked={current.reboot}
                  onChange={(event) =>
                    setCurrent({ ...current, reboot: event.target.checked })
                  }
                />
              }
            />,
            "reboot",
          )}
        {advanced === true &&
          row(
            t("Repository"),
            <FormControlLabel
              label={t("Activate the auxiliary packages repository")}
              control={
                <Checkbox
                  checked={current.aux}
                  onChange={(event) =>
                    setCurrent({ ...current, aux: event.target.checked })
                  }
                />
              }
            />,
            "aux",
          )}
        {row(
          t("Usage"),
          t(
            "In order to apply these settings a firmware update must be performed after save, which can include a reboot of the system.",
          ),
          "usage",
        )}
        {row(
          "",
          <Box>
            <Stack direction="row" spacing={1}>
              <Button variant="contained" onClick={() => void save()}>
                {t("Save")}
              </Button>
              <Button onClick={settings.reload}>{t("Cancel")}</Button>
            </Stack>
          </Box>,
          "save",
          true,
        )}
      </TableBody>
    </Table>
  );
}
