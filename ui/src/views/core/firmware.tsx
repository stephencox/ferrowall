// views/OPNsense/Core/firmware.volt: System: Firmware, its six tabs (Status, Settings,
// Changelog, Updates, Plugins, Packages), each the menu's `#fragment`. An action runs with
// its output followed until done (or the system reboots, waited out); one already running
// when the page opens is followed without starting another.
import Box from "@mui/material/Box";
import CircularProgress from "@mui/material/CircularProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useEffect, useRef, useState } from "react";
import { useTranslations } from "../../i18n";
import { navigate } from "../../navigation";
import {
  Controller,
  initial,
  PLUGINS,
  TABS,
  type State,
} from "./firmware/controller";
import { FirmwareDialog } from "./firmware/dialogs";
import { SettingsTab, useSettings } from "./firmware/settings";
import {
  ChangelogTab,
  PackagesTab,
  PluginsTab,
  StatusTab,
  UpdatesTab,
} from "./firmware/tabs";

const PATH = "/ui/core/firmware";

const tabIndex = (tab: string) => TABS.indexOf(tab as (typeof TABS)[number]);

export function CoreFirmware({ tab }: { tab: string }) {
  const t = useTranslations();
  const [state, setState] = useState<State>(() =>
    initial(Math.max(tabIndex(tab), 0)),
  );
  const [control] = useState(() => new Controller(setState));
  const [saving, setSaving] = useState(false);
  const settings = useSettings();
  const [pluginSearch, setPluginSearch] = useState("");
  const [packageSearch, setPackageSearch] = useState("");
  const [pluginsFull, setPluginsFull] = useState(false);
  const [changelogFull, setChangelogFull] = useState(false);
  // The URL's fragment names the tab: one moved to (a menu entry, back) shows it.
  const [followed, setFollowed] = useState(tab);
  if (tab !== followed) {
    setFollowed(tab);
    const named = tabIndex(tab);
    if (named !== -1) setState({ ...state, shown: named });
  }
  // document.ready, once: the fragment the page opened with may ask for a check.
  const [opened] = useState(tab);
  useEffect(() => {
    control.start(opened);
    return () => control.stop();
  }, [control, opened]);
  // A tab shown is the URL's fragment, as the page's history.pushState() keeps it.
  const pushed = useRef(state.shown);
  useEffect(() => {
    if (pushed.current === state.shown) return;
    pushed.current = state.shown;
    const name = TABS[state.shown];
    if (name && name !== tab) navigate(PATH, name);
  }, [state.shown, tab]);

  const spinner = (on: boolean) =>
    on ? <CircularProgress size={12} sx={{ ml: 1 }} /> : null;
  const labels = [
    [t("Status"), spinner(state.loading)],
    [t("Settings"), spinner(saving)],
    [t("Changelog"), null],
    [t("Updates"), spinner(state.busy)],
    [t("Plugins"), null],
    [t("Packages"), null],
  ] as const;
  const panels = [
    <StatusTab
      key="status"
      info={state.info}
      control={control}
      logCleared={state.logCleared}
      onPlugins={() => control.show(PLUGINS)}
    />,
    <SettingsTab
      key="settings"
      settings={settings}
      onSaving={setSaving}
      onSaved={() => control.packagesInfo(true)}
      onRefused={(messages) => control.refused(messages)}
    />,
    <ChangelogTab
      key="changelog"
      info={state.info}
      control={control}
      full={changelogFull}
      onFull={() => setChangelogFull(true)}
    />,
    <UpdatesTab
      key="updates"
      log={state.log}
      list={state.list}
      control={control}
    />,
    <PluginsTab
      key="plugins"
      info={state.info}
      control={control}
      search={pluginSearch}
      onSearch={setPluginSearch}
      full={pluginsFull}
      onFull={() => setPluginsFull(true)}
    />,
    <PackagesTab
      key="packages"
      info={state.info}
      control={control}
      search={packageSearch}
      onSearch={setPackageSearch}
    />,
  ];
  return (
    <Stack spacing={2}>
      {/* Six tabs are wider than a phone: the bar scrolls rather than the page. */}
      <Tabs
        value={state.shown}
        onChange={(_, next: number) => control.show(next)}
        variant="scrollable"
        allowScrollButtonsMobile
      >
        {labels.map(([label, progress]) => (
          <Tab
            key={label}
            label={
              <span>
                {label}
                {progress}
              </span>
            }
          />
        ))}
      </Tabs>
      <Box role="tabpanel">{panels[state.shown]}</Box>
      <FirmwareDialog dialog={state.dialog} onDone={() => control.dismiss()} />
    </Stack>
  );
}
