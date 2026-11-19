// Markup the project signs (a changelog, upgrade instructions), which the stock pages put
// into a dialog as HTML. Here it is parsed (never run) and rebuilt from an allowlist of
// elements: scripts, handlers, styles and any link that is not http(s) or mailto are
// dropped, the text of a dropped element kept where it is harmless.
import { createElement, type ReactNode } from "react";

const ALLOWED = new Set([
  "a",
  "b",
  "blockquote",
  "br",
  "code",
  "em",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "hr",
  "i",
  "li",
  "ol",
  "p",
  "pre",
  "small",
  "strong",
  "table",
  "tbody",
  "td",
  "th",
  "thead",
  "tr",
  "u",
  "ul",
]);

/** Elements whose content is never shown. */
const DROPPED = new Set([
  "script",
  "style",
  "iframe",
  "object",
  "embed",
  "template",
]);

function safeLink(href: string | null): string | undefined {
  if (href === null) return undefined;
  return /^(https?:|mailto:)/i.test(href.trim()) ? href : undefined;
}

function build(node: Node, key: number): ReactNode {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent;
  if (!(node instanceof Element)) return null;
  const name = node.tagName.toLowerCase();
  if (DROPPED.has(name)) return null;
  const children = Array.from(node.childNodes).map((child, index) =>
    build(child, index),
  );
  if (!ALLOWED.has(name)) return children.length ? children : null;
  if (name === "a") {
    const href = safeLink(node.getAttribute("href"));
    return createElement(
      "a",
      href
        ? { key, href, target: "_blank", rel: "noopener noreferrer" }
        : { key },
      ...children,
    );
  }
  return createElement(name, { key }, ...(children.length ? children : []));
}

export function Markup({ html }: { html: string }) {
  const body = new DOMParser().parseFromString(html, "text/html").body;
  return (
    <div>
      {Array.from(body.childNodes).map((node, index) => build(node, index))}
    </div>
  );
}
