// www/js/widgets/Notes.js: the user's note as plain text, its lines kept, edited in the
// options dialog ("Note editor") and kept in the saved layout.
import Box from "@mui/material/Box";
import type { WidgetProps, WidgetType } from "../Widget";

function NotesWidget({ config }: WidgetProps) {
  const note = typeof config.note === "string" ? config.note : "";
  return (
    <Box sx={{ p: 1.25, whiteSpace: "pre-wrap", overflowWrap: "break-word" }}>
      {note}
    </Box>
  );
}

export const Notes: WidgetType = {
  component: NotesWidget,
  options: (translations) => ({
    note: { title: translations.title, type: "textarea", default: "" },
  }),
  dialogTitle: (translations) => translations.titleedit ?? "",
};
