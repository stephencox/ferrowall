// A page the UI doesn't have: core pages not ported yet and plugins' pages, which the PHP
// GUI beside ferrowall serves.
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import Button from "@mui/material/Button";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useTranslations } from "../i18n";

export function PhpGuiPage({ url }: { url: string }) {
  const t = useTranslations();
  return (
    <Stack spacing={2} data-php-gui="" sx={{ alignItems: "flex-start" }}>
      <Typography>{t("This page opens in the PHP GUI.")}</Typography>
      <Button
        variant="contained"
        href={url}
        target="_blank"
        rel="noopener noreferrer"
        endIcon={<OpenInNewIcon />}
      >
        {t("Open in the PHP GUI")}
      </Button>
    </Stack>
  );
}
