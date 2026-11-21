// views/OPNsense/Firewall/category.volt: Firewall: Categories, the category grid over the
// categoryEdit form: `color` as a dot of that colour, and the grid's footer commands
// `upload` (Import csv, SimpleFileUploadDlg) and `download` (Export as csv).
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import LinearProgress from "@mui/material/LinearProgress";
import { useState } from "react";
import { useForm, useFormGrid } from "../../forms/useForm";
import { CsvImportDialog } from "../../grid/CsvImportDialog";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

const API = "/api/firewall/category/";

export function FirewallCategory() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Firewall", "categoryEdit");
  const grid = useFormGrid(
    "OPNsense",
    "Firewall",
    "categoryEdit",
    "categoryEdit",
  );
  const [importing, setImporting] = useState(false);
  const [reload, setReload] = useState(0);
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <>
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit category")}
        reload={reload}
        formatters={{
          color: (row: Row) =>
            typeof row.color === "string" && row.color !== "" ? (
              <Box
                component="span"
                title={row.color}
                sx={{
                  display: "inline-block",
                  width: 12,
                  height: 12,
                  borderRadius: "50%",
                  bgcolor: `#${row.color}`,
                }}
              />
            ) : null,
        }}
        actions={
          <>
            <Button size="small" onClick={() => setImporting(true)}>
              {t("Import csv")}
            </Button>
            <Button
              size="small"
              component="a"
              href={`${API}download`}
              target="_blank"
            >
              {t("Export as csv")}
            </Button>
          </>
        }
        endpoints={{
          search: `${API}search_item`,
          get: `${API}get_item/`,
          set: `${API}set_item/`,
          add: `${API}add_item/`,
          del: `${API}del_item/`,
        }}
      />
      <CsvImportDialog
        open={importing}
        title={t("Import csv")}
        endpoint={`${API}upload`}
        onClose={() => setImporting(false)}
        onDone={() => setReload((count) => count + 1)}
      />
    </>
  );
}
