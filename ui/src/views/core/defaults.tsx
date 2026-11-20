// views/OPNsense/Core/defaults.volt: System: Configuration: Defaults. "Full": what the
// factory reset does (with the LAN address the factory config gives), and the reset itself,
// which configd runs and powers off after; "Components": the config's sections, any of
// them reset after a warning.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import {
  useCallback,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
} from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { useTranslations } from "../../i18n";

const API = "/api/core/defaults/";

interface Section {
  description: string;
  installed: string;
  id: string;
}

function Full() {
  const t = useTranslations();
  const [address, setAddress] = useState<string>();
  const [resetting, setResetting] = useState(false);
  useEffect(() => {
    call<{ default_ip?: string }>("GET", `${API}get`).then(
      (data) => setAddress(data.default_ip),
      () => undefined,
    );
  }, []);
  if (!address) return null;
  const start = () => {
    setResetting(true);
    void call("POST", `${API}factory_defaults`, {}).catch(() => undefined);
  };
  return (
    <Stack spacing={1} sx={{ p: 2 }}>
      <Typography sx={{ fontWeight: "bold" }}>
        {t('If you click "Yes", the system will:')}
      </Typography>
      <ul>
        <li>{t("Reset to factory defaults")}</li>
        <li>
          {t("LAN IP address will be reset to %s").replace("%s", address)}
        </li>
        <li>
          {t(
            "System will be configured as a DHCP server on the default LAN interface",
          )}
        </li>
        <li>
          {t(
            "WAN interface will be set to obtain an address automatically from a DHCP server",
          )}
        </li>
        <li>{t("Admin user name and password will be reset")}</li>
        <li>{t("Shut down after changes are complete")}</li>
      </ul>
      <Typography sx={{ fontWeight: "bold" }}>
        {t("Are you sure you want to proceed?")}
      </Typography>
      <Stack direction="row" spacing={1}>
        <Button variant="contained" onClick={start}>
          {t("Yes")}
        </Button>
        <Button href="/">{t("No")}</Button>
      </Stack>
      <Dialog open={resetting}>
        <DialogTitle>{t("Configuration defaults")}</DialogTitle>
        <DialogContent>
          {t(
            "The system will install the configuration defaults now and power off when finished.",
          )}
        </DialogContent>
      </Dialog>
    </Stack>
  );
}

function Components() {
  const t = useTranslations();
  const id = useId();
  const [sections, setSections] = useState<Section[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [asking, setAsking] = useState(false);
  const [failure, setFailure] = useState<string>();
  const load = useCallback(() => {
    call<{ items?: Section[] }>("GET", `${API}get_installed_sections`).then(
      (data) => setSections(data.items ?? []),
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  useEffect(load, [load]);
  const reset = () => {
    call("POST", `${API}reset`, { items: chosen }).then(
      () => {
        setAsking(false);
        setChosen([]);
        load();
      },
      (error: unknown) => {
        setAsking(false);
        setFailure(describe(error));
      },
    );
  };
  return (
    <Stack spacing={2} sx={{ p: 2 }}>
      {failure && <Alert severity="error">{failure}</Alert>}
      <Typography sx={{ fontWeight: "bold" }}>
        {t(
          "Danger zone, only reset configuration sections if you understand the impact.",
        )}
      </Typography>
      <Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
        <FormControl size="small" fullWidth>
          <InputLabel shrink htmlFor={id}>
            {t("Sections")}
          </InputLabel>
          <NativeSelect
            value={chosen}
            onChange={(event: ChangeEvent<HTMLSelectElement>) =>
              setChosen(
                Array.from(
                  event.target.selectedOptions,
                  (option) => option.value,
                ),
              )
            }
            input={<OutlinedInput label={t("Sections")} notched />}
            inputProps={{ id, multiple: true, size: 10 }}
          >
            {sections.map((section) => (
              <option key={section.id} value={section.id}>
                {`${section.description} [${section.id}]${
                  section.installed === "0" ? ` ${t("(not installed)")}` : ""
                }`}
              </option>
            ))}
          </NativeSelect>
        </FormControl>
        <Button variant="contained" onClick={() => setAsking(true)}>
          {t("Reset")}
        </Button>
      </Stack>
      <Dialog open={asking} onClose={() => setAsking(false)}>
        <DialogTitle>{t("Reset")}</DialogTitle>
        <DialogContent sx={{ whiteSpace: "pre-line" }}>
          {t(
            "Are you sure you want to reset selected configuration sections?\n Removing parts of the configuration does not warrant consistency and may lead to unexpected behavior.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("No")}</Button>
          <Button color="error" onClick={reset}>
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}

export function CoreDefaults({ tab }: { tab: string }) {
  const t = useTranslations();
  const [shown, setShown] = useState(
    tab === "components" ? "components" : "full",
  );
  return (
    <Paper>
      <Tabs value={shown} onChange={(_, value: string) => setShown(value)}>
        <Tab value="full" label={t("Full")} />
        <Tab value="components" label={t("Components")} />
      </Tabs>
      {/* Both panes load with the page, as the view's tabs do. */}
      <Box hidden={shown !== "full"}>
        <Full />
      </Box>
      <Box hidden={shown !== "components"}>
        <Components />
      </Box>
    </Paper>
  );
}
