// OPNsense's form help and section titles, which it writes with a little markup (links,
// bold, line breaks): shown with only that markup kept. Every other element becomes its
// text (a script or style, nothing), and attributes other than a link's address are dropped.
import { Fragment, type ReactNode } from "react";

const KEPT = new Set([
  "b",
  "strong",
  "i",
  "em",
  "code",
  "br",
  "p",
  "ul",
  "ol",
  "li",
]);
const DROPPED = new Set(["script", "style", "template", "noscript"]);

/** A link's address, when it is http, https or a path on this server. */
function address(href: string | null): string | null {
  if (href === null) return null;
  const trimmed = href.trim();
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  if (/^[/#?]/.test(trimmed) && !trimmed.startsWith("//")) return trimmed;
  return null;
}

function rendered(node: Node, key: number): ReactNode {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent;
  if (!(node instanceof Element)) return null;
  const tag = node.tagName.toLowerCase();
  if (DROPPED.has(tag)) return null;
  const children = [...node.childNodes].map(rendered);
  if (tag === "a") {
    const href = address(node.getAttribute("href"));
    if (href === null) return <Fragment key={key}>{children}</Fragment>;
    const external = /^https?:\/\//i.test(href);
    return (
      <a
        key={key}
        href={href}
        {...(external && { target: "_blank", rel: "noopener noreferrer" })}
      >
        {children}
      </a>
    );
  }
  if (tag === "br") return <br key={key} />;
  if (KEPT.has(tag)) {
    const Tag = tag as "b";
    return <Tag key={key}>{children}</Tag>;
  }
  return <Fragment key={key}>{children}</Fragment>;
}

export function Markup({ html }: { html: string }) {
  const body = new DOMParser().parseFromString(html, "text/html").body;
  return <>{[...body.childNodes].map(rendered)}</>;
}
