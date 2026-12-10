// views/OPNsense/Core/initial_setup.volt: System: Configuration: Wizard. Its tabs in order
// (a welcome, the five wizard forms over the one `wizard` model, a finish), each shown once
// reached. "Next" saves the whole model to `initial_setup/set` and moves on unless a message
// names a field of this tab; the WAN type shows its own rows (`.wan_options_<type>`);
// "Apply" runs `configure` and "Abort" `abort`, each then going to the stock finish page.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useEffect, useMemo, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { FormBody, type Messages, type View } from "../../forms/FormBody";
import {
  fieldsOf,
  fromModel,
  toModel,
  type ModelData,
} from "../../forms/model";
import type { FormDefinition } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";
import { byAction } from "../trust/shared";

const API = "/api/core/initial_setup/";
/** Where the stock wizard goes when done or stopped. */
const DONE = "/index.php?wizard_done";

const shown = byAction("wizard.interfaces.wan.ipv4_type", "wan_options");

interface Answer {
  result?: string;
  status?: string;
  validations?: Messages;
}

type Step =
  | { title: string; message: string }
  | { title: string; form: FormDefinition };

export function CoreInitialSetup() {
  const t = useTranslations();
  const general = useForm("OPNsense", "Core", "wizard_general_info");
  const wan = useForm("OPNsense", "Core", "wizard_network_wan");
  const lan = useForm("OPNsense", "Core", "wizard_network_lan");
  const deployment = useForm("OPNsense", "Core", "wizard_deployment_type");
  const password = useForm("OPNsense", "Core", "wizard_root_password");
  /** The five forms once all are in, and every field of them together: the one model
   * they post. */
  const loaded = useMemo(() => {
    const forms = [general, wan, lan, deployment, password];
    const ready = forms.filter(
      (form): form is FormDefinition =>
        form !== undefined && !(form instanceof Error),
    );
    return ready.length === forms.length ? ready : undefined;
  }, [general, wan, lan, deployment, password]);
  const failed = [general, wan, lan, deployment, password].find(
    (form) => form instanceof Error,
  );
  const all = useMemo<FormDefinition | undefined>(
    () =>
      loaded && {
        sections: loaded.flatMap((form) => form.sections),
        advanced: false,
        help: false,
      },
    [loaded],
  );
  const [model, setModel] = useState<ModelData>();
  const [errors, setErrors] = useState<Messages>({});
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  const [step, setStep] = useState(0);
  const [reached, setReached] = useState(0);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();

  useEffect(() => {
    if (!all) return;
    call<unknown>("GET", `${API}get`).then(
      (data) => setModel(fromModel(data, all)),
      (error: unknown) => setFailure(describe(error)),
    );
  }, [all]);

  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!loaded || !all || !model)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const steps: Step[] = [
    {
      title: t("Welcome"),
      message: t(
        "This wizard will guide you through the initial system configuration. The wizard may be stopped at any time by clicking the logo image at the top of the screen.",
      ),
    },
    { title: t("General Information"), form: loaded[0] as FormDefinition },
    { title: t("Network [WAN]"), form: loaded[1] as FormDefinition },
    { title: t("Network [LAN]"), form: loaded[2] as FormDefinition },
    { title: t("Deployment type"), form: loaded[3] as FormDefinition },
    { title: t("Set initial password"), form: loaded[4] as FormDefinition },
    {
      title: t("Finish"),
      message: t(
        "This is the last step in the wizard, click apply to reconfigure the firewall.",
      ),
    },
  ];
  const current = steps[step] as Step;
  const go = (index: number) => {
    setStep(index);
    setReached((was) => Math.max(was, index));
  };

  const post = async (action: string) => {
    setBusy(true);
    setFailure(undefined);
    try {
      return await call<Answer>(
        "POST",
        `${API}${action}`,
        toModel(all, model.values),
      );
    } catch (error: unknown) {
      setFailure(describe(error));
      return undefined;
    } finally {
      setBusy(false);
    }
  };
  const next = async () => {
    const answer = await post("set");
    if (!answer) return;
    const messages = answer.validations ?? {};
    setErrors(messages);
    const here =
      "form" in current
        ? fieldsOf(current.form).some((field) => field.id in messages)
        : false;
    if (!here) go(step + 1);
  };
  const apply = async () => {
    const answer = await post("configure");
    if (!answer) return;
    if (answer.validations) {
      setErrors(answer.validations);
      return;
    }
    window.location.assign(DONE);
  };
  const abort = () => {
    call("POST", `${API}abort`, {}).then(
      () => window.location.assign(DONE),
      (error: unknown) => setFailure(describe(error)),
    );
  };

  return (
    <Paper>
      <Tabs value={step} onChange={(_, index: number) => setStep(index)}>
        {steps.map((found, index) => (
          <Tab
            key={found.title}
            value={index}
            label={found.title}
            sx={index > reached ? { display: "none" } : undefined}
          />
        ))}
      </Tabs>
      <Stack spacing={2} sx={{ p: 2 }}>
        {failure && <Alert severity="error">{failure}</Alert>}
        {"message" in current ? (
          <Alert severity="info" icon={false}>
            {current.message}
          </Alert>
        ) : (
          <FormBody
            form={current.form}
            model={model}
            errors={errors}
            view={view}
            onView={setView}
            shown={shown}
            onChange={(id, value) =>
              setModel((was) =>
                was ? { ...was, values: { ...was.values, [id]: value } } : was,
              )
            }
          />
        )}
        <Stack
          direction="row"
          spacing={1}
          sx={{ justifyContent: "space-between" }}
        >
          {step < steps.length - 1 ? (
            <Button
              variant="contained"
              disabled={busy}
              onClick={() => void next()}
            >
              {t("Next")}
            </Button>
          ) : (
            <Button
              variant="contained"
              disabled={busy}
              onClick={() => void apply()}
              endIcon={busy ? <CircularProgress size={16} /> : undefined}
            >
              {t("Apply")}
            </Button>
          )}
          {step === 0 && (
            <Button variant="contained" onClick={abort}>
              {t("Abort")}
            </Button>
          )}
        </Stack>
      </Stack>
    </Paper>
  );
}
