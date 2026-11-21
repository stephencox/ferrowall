// What the legacy list pages share: a row's links (the app follows them itself, as the
// stock page's plain links) and the stock delete question (BootstrapDialog's No and Yes).
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import Link from "@mui/material/Link";
import type { MouseEvent, ReactNode } from "react";
import { useTranslations } from "../i18n";
import { navigate } from "../navigation";

export function PageLink({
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

export function Confirm({
  title,
  question,
  onNo,
  onYes,
}: {
  title: string;
  question: string;
  onNo: () => void;
  onYes: () => void;
}) {
  const t = useTranslations();
  return (
    <Dialog open onClose={onNo}>
      <DialogTitle>{title}</DialogTitle>
      <DialogContent>{question}</DialogContent>
      <DialogActions>
        <Button onClick={onNo}>{t("No")}</Button>
        <Button onClick={onYes}>{t("Yes")}</Button>
      </DialogActions>
    </Dialog>
  );
}
