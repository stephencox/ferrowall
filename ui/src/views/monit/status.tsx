// views/OPNsense/Monit/status.volt: Services: Monit: Status. Monit's own text page
// (`monit/status/get/html`, posted as ajaxCall does), its entities decoded as the volt's
// decodeEntities() does, shown in the message region. The page is rebuilt from what the
// controller makes of it (a div, a pre, and spans or strongs by Bootstrap's text classes);
// anything else is shown as its text.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import { createElement, useEffect, useState, type ReactNode } from "react";
import { call } from "../../api";
import { decodeEntities } from "../../html";

/** Bootstrap's text classes as the theme's colours. */
const COLORS: Record<string, string> = {
  "text-info": "info.main",
  "text-danger": "error.main",
  "text-success": "success.main",
  "text-warning": "warning.main",
  "text-primary": "primary.main",
};

function build(node: Node, key: number): ReactNode {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent;
  if (!(node instanceof Element)) return null;
  const name = node.tagName.toLowerCase();
  const children = Array.from(node.childNodes).map((child, index) =>
    build(child, index),
  );
  if (name === "span" || name === "strong") {
    const color = COLORS[node.getAttribute("class") ?? ""];
    return (
      <Box
        key={key}
        component="span"
        sx={{ color, fontWeight: name === "strong" ? 700 : undefined }}
      >
        {children}
      </Box>
    );
  }
  if (name === "pre" || name === "div")
    return createElement(name, { key }, ...children);
  return children;
}

export function MonitStatus() {
  const [status, setStatus] = useState<string>();
  const [failure, setFailure] = useState(false);
  useEffect(() => {
    call<{ status?: unknown }>("POST", "/api/monit/status/get/html", {}).then(
      (answer) =>
        setStatus(typeof answer.status === "string" ? answer.status : ""),
      () => setFailure(true),
    );
  }, []);
  if (failure || status === undefined) return null;
  const html = decodeEntities(status);
  const body = new DOMParser().parseFromString(html, "text/html").body;
  return (
    <Alert severity="info" icon={false} sx={{ "& pre": { m: 0 } }}>
      {Array.from(body.childNodes).map((node, index) => build(node, index))}
    </Alert>
  );
}
