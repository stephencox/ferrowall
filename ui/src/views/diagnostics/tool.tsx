// What the DNS Lookup, Port Probe and Trace Route views share: their settings form, and a
// button (base_apply_button.volt) that posts it to `set` and hands the answer's `response`
// to the page to draw (`saveFormToEndpoint()` with its own callback).
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import { useState, type ReactNode } from "react";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition } from "../../forms/types";
import { useForm } from "../../forms/useForm";

export function Tool({
  form: name,
  api,
  label,
  intro,
  render,
}: {
  form: string;
  api: string;
  label: string;
  intro?: ReactNode;
  render: (response: unknown) => ReactNode;
}) {
  const form = useForm("OPNsense", "Diagnostics", name);
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form) return <LinearProgress />;
  return (
    <ToolForm
      form={form}
      api={api}
      label={label}
      intro={intro}
      render={render}
    />
  );
}

function ToolForm({
  form,
  api,
  label,
  intro,
  render,
}: {
  form: FormDefinition;
  api: string;
  label: string;
  intro?: ReactNode;
  render: (response: unknown) => ReactNode;
}) {
  const settings = useModelForm(form, `${api}get`, `${api}set`);
  const [response, setResponse] = useState<{ value: unknown }>();
  const run = async () => {
    const answer = (await settings.submit()) as
      | (Record<string, unknown> & { result?: string })
      | undefined;
    if (answer?.result === "ok") setResponse({ value: answer.response });
  };
  return (
    <Stack spacing={2}>
      {intro}
      <Paper variant="outlined" sx={{ p: 2 }}>
        <Stack spacing={3}>
          {settings.body}
          <Box>
            <Button
              variant="contained"
              disabled={settings.busy}
              onClick={() => void run()}
              endIcon={
                settings.busy ? <CircularProgress size={16} /> : undefined
              }
            >
              {label}
            </Button>
          </Box>
        </Stack>
      </Paper>
      {response && render(response.value)}
    </Stack>
  );
}
