// views/OPNsense/Auth/priv.volt: System: Access: Privileges, each privilege of the ACL with
// its URL patterns (one per line) and how many users and groups hold it; a privilege is only
// edited (who holds it), never added, cloned or deleted.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import { Fragment } from "react";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import type { GridColumn } from "../../forms/types";
import { useTranslations } from "../../i18n";
import { keyer } from "../../unique";

const API = "/api/auth/priv/";

export function AuthPriv() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Auth", "dialogPriv");
  const grid = useFormGrid("OPNsense", "Auth", "dialogPriv", "dialogPriv");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  const formatters = {
    lines: (row: Row, column: GridColumn) => {
      const value = row[column["column-id"]];
      const text = typeof value === "string" ? value : "";
      const lineKey = keyer();
      return text.split("\n").map((line, index) => (
        <Fragment key={lineKey(line)}>
          {index > 0 && <br />}
          {line}
        </Fragment>
      ));
    },
    count: (row: Row, column: GridColumn) => {
      const value = row[column["column-id"]];
      // An empty list is truthy in the stock JS: it shows 0.
      return Array.isArray(value) ? value.length : "";
    },
  };
  return (
    <Stack spacing={2}>
      {failed instanceof Error && (
        <Alert severity="error">{failed.message}</Alert>
      )}
      {!dialog || !grid
        ? !failed && <LinearProgress />
        : !(dialog instanceof Error) &&
          !(grid instanceof Error) && (
            <ModelGrid
              grid={grid}
              dialog={dialog}
              title={t("Edit Privilege")}
              formatters={formatters}
              commands={() => ["edit"]}
              datakey="id"
              endpoints={{
                search: `${API}search/`,
                get: `${API}get_item/`,
                set: `${API}set_item/`,
              }}
            />
          )}
    </Stack>
  );
}
