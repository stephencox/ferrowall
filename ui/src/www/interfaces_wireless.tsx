// www/interfaces_wireless.php and www/interfaces_wireless_edit.php: Interfaces: Wireless:
// Devices, over /ferrowall/www/. The list of clones, each with edit and delete (asked first,
// as the stock dialog asks); the edit page's parent radio and description, its mode and
// clone name kept as the page's hidden fields. A save goes back to the list, as the page's
// redirect; a refused one shows the page's errors and keeps the form.
import AddIcon from "@mui/icons-material/Add";
import DeleteIcon from "@mui/icons-material/Delete";
import EditIcon from "@mui/icons-material/Edit";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import {
  useCallback,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { navigate } from "../navigation";
import { InputErrors } from "./InputErrors";

const LIST = "/ferrowall/www/interfaces_wireless.php";
const EDIT = "/ferrowall/www/interfaces_wireless_edit.php";
const LIST_PAGE = "/interfaces_wireless.php";
const EDIT_PAGE = "/interfaces_wireless_edit.php";

interface Row {
  id: number;
  cloneif: string;
  mode: string;
  descr: string;
}

interface Clone {
  if: string;
  cloneif: string;
  mode: string;
  descr: string;
}

interface EditData {
  clones: Clone[];
  new: Clone;
  radios: string[];
}

interface Answer {
  result: string;
  input_errors?: string[];
}

/** A link the app follows itself, as the stock page's plain link. */
function PageLink({
  href,
  label,
  icon,
}: {
  href: string;
  label: string;
  icon: ReactNode;
}) {
  return (
    <IconButton
      component={Link}
      href={href}
      aria-label={label}
      title={label}
      size="small"
      onClick={(event: MouseEvent) => {
        event.preventDefault();
        navigate(href);
      }}
    >
      {icon}
    </IconButton>
  );
}

export function InterfacesWireless() {
  const t = useTranslations();
  const [clones, setClones] = useState<Row[]>();
  const [deleting, setDeleting] = useState<number>();
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();

  const load = useCallback(() => {
    call<{ clones: Row[] }>("GET", LIST).then(
      (found) => setClones(found.clones),
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  useEffect(load, [load]);

  const remove = async (id: number) => {
    setDeleting(undefined);
    try {
      const answer = await call<Answer>("POST", LIST, {
        action: "del",
        id: String(id),
      });
      setErrors(answer.result === "failed" ? answer.input_errors : undefined);
      load();
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };

  if (!clones)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  return (
    <Stack spacing={2}>
      {errors && <InputErrors errors={errors} />}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper variant="outlined">
        <Table size="small">
          <TableHead>
            <TableRow>
              <TableCell>{t("Interface")}</TableCell>
              <TableCell>{t("Mode")}</TableCell>
              <TableCell>{t("Description")}</TableCell>
              <TableCell sx={{ whiteSpace: "nowrap" }}>
                <PageLink
                  href={EDIT_PAGE}
                  label={t("Add")}
                  icon={<AddIcon fontSize="small" />}
                />
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {clones.map((clone) => (
              <TableRow key={clone.id}>
                <TableCell>{clone.cloneif}</TableCell>
                <TableCell>{clone.mode}</TableCell>
                <TableCell>{clone.descr}</TableCell>
                <TableCell sx={{ whiteSpace: "nowrap" }}>
                  <PageLink
                    href={`${EDIT_PAGE}?id=${String(clone.id)}`}
                    label={t("Edit")}
                    icon={<EditIcon fontSize="small" />}
                  />
                  <IconButton
                    aria-label={t("Delete")}
                    title={t("Delete")}
                    size="small"
                    onClick={() => setDeleting(clone.id)}
                  >
                    <DeleteIcon fontSize="small" />
                  </IconButton>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Paper>
      {deleting !== undefined && (
        <Dialog open onClose={() => setDeleting(undefined)}>
          <DialogTitle>{t("Wireless")}</DialogTitle>
          <DialogContent>
            {t("Do you really want to delete this wireless clone?")}
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setDeleting(undefined)}>{t("No")}</Button>
            <Button onClick={() => void remove(deleting)}>{t("Yes")}</Button>
          </DialogActions>
        </Dialog>
      )}
    </Stack>
  );
}

/** `isset($_GET['id']) && !empty($a_clones[$_GET['id']])`: the clone the page edits. */
function editedId(search: string, count: number): number | undefined {
  const id = new URLSearchParams(search).get("id") ?? "";
  const index = Number(id);
  return /^(0|[1-9][0-9]*)$/.test(id) && index < count ? index : undefined;
}

export function InterfacesWirelessEdit() {
  const t = useTranslations();
  const parentId = useId();
  const [data, setData] = useState<EditData>();
  const [values, setValues] = useState<Clone>();
  const [id, setId] = useState<number>();
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    call<EditData>("GET", EDIT).then(
      (found) => {
        const edited = editedId(window.location.search, found.clones.length);
        const shown = edited === undefined ? found.new : found.clones[edited];
        setData(found);
        setId(edited);
        if (shown)
          setValues({ ...shown, if: shown.if || (found.radios[0] ?? "") });
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);

  if (!data || !values)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const save = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<Answer>("POST", EDIT, {
        if: values.if,
        descr: values.descr,
        mode: values.mode,
        cloneif: values.cloneif,
        ...(id === undefined ? {} : { id: String(id) }),
        Submit: "Save",
      });
      if (answer.result === "failed") setErrors(answer.input_errors);
      else navigate(LIST_PAGE);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Stack spacing={2}>
      {errors && <InputErrors errors={errors} />}
      {failure && <Alert severity="error">{failure}</Alert>}
      {busy && <LinearProgress />}
      <Paper variant="outlined">
        <Table size="small">
          <TableHead>
            <TableRow>
              <TableCell colSpan={2}>
                <strong>{t("Wireless clone configuration")}</strong>
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            <TableRow>
              <TableCell sx={{ width: "22%" }}>
                {t("Parent interface")}
              </TableCell>
              <TableCell>
                <FormControl size="small" sx={{ minWidth: 240 }}>
                  <InputLabel shrink htmlFor={parentId}>
                    {t("Parent interface")}
                  </InputLabel>
                  <NativeSelect
                    value={values.if}
                    onChange={(event: ChangeEvent<HTMLSelectElement>) =>
                      setValues({ ...values, if: event.target.value })
                    }
                    input={
                      <OutlinedInput label={t("Parent interface")} notched />
                    }
                    inputProps={{ id: parentId }}
                  >
                    {data.radios.map((radio) => (
                      <option key={radio} value={radio}>
                        {radio}
                      </option>
                    ))}
                  </NativeSelect>
                </FormControl>
              </TableCell>
            </TableRow>
            <TableRow>
              <TableCell>{t("Description")}</TableCell>
              <TableCell>
                <TextField
                  size="small"
                  label={t("Description")}
                  value={values.descr}
                  onChange={(event) =>
                    setValues({ ...values, descr: event.target.value })
                  }
                  helperText={t(
                    "You may enter a description here for your reference (not parsed).",
                  )}
                />
              </TableCell>
            </TableRow>
          </TableBody>
        </Table>
        <Box sx={{ p: 2, display: "flex", gap: 1 }}>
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
      </Paper>
    </Stack>
  );
}
