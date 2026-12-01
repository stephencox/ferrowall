// The SAD and SPD pages' `tunnel_info` formatter: a row's ikeid or reqid, with the info
// icon titled by its phase 1 or phase 2 description when there is one.
import InfoOutlinedIcon from "@mui/icons-material/InfoOutlined";
import Tooltip from "@mui/material/Tooltip";
import type { GridColumn } from "../../forms/types";
import type { Row } from "../../grid/search";
import { text } from "./grid";

export function tunnelInfo(row: Row, column: GridColumn) {
  const id = column["column-id"];
  const value = row[id];
  if (value === null || value === undefined) return "";
  const label = text(row[id === "reqid" ? "phase2desc" : "phase1desc"]).replace(
    '"',
    "'",
  );
  return (
    <>
      {text(value)}
      {label && (
        <Tooltip title={label}>
          <InfoOutlinedIcon
            fontSize="inherit"
            titleAccess={label}
            sx={{ ml: 0.5, verticalAlign: "middle" }}
          />
        </Tooltip>
      )}
    </>
  );
}
