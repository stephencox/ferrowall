import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { GuardBanner } from "./GuardBanner";
import type { ShellFacts } from "./types";

const MESSAGE =
  "This page changed in OPNsense 26.7.11 since ferrowall 0.1.0 was verified against OPNsense 26.7.10p1. It is read-only in ferrowall: make the change in the OPNsense GUI.";

const facts: ShellFacts = {
  user: "root",
  hostname: "labgate.internal",
  language: "en_US",
  php_gui: { protocol: "https", port: "443" },
  product_version: "26.7.11",
  guard: {
    installed: "26.7.11",
    verified: ["26.7.10p1"],
    readonly: ["/ui/cron", "/system_general.php"],
    message: MESSAGE,
  },
};

test("a read-only page says so and links to the PHP GUI", () => {
  render(<GuardBanner facts={facts} path="/ui/cron" />);
  const alert = screen.getByRole("alert");
  expect(alert).toHaveTextContent(MESSAGE);
  const link = screen.getByRole("link", {
    name: "Open this page in the OPNsense GUI",
  });
  expect(link).toHaveAttribute(
    "href",
    `https://${window.location.hostname}:443/ui/cron`,
  );
  expect(link).toHaveAttribute("target", "_blank");
  expect(link).toHaveAttribute("rel", "noopener noreferrer");
});

test("other pages show nothing", () => {
  const { container } = render(
    <GuardBanner facts={facts} path="/ui/core/tunables" />,
  );
  expect(container).toBeEmptyDOMElement();
  const none = render(
    <GuardBanner facts={{ ...facts, guard: undefined }} path="/ui/cron" />,
  );
  expect(none.container).toBeEmptyDOMElement();
});

test("a page's query and fragment don't matter", () => {
  render(<GuardBanner facts={facts} path="/ui/cron#jobs" />);
  expect(
    screen.getByRole("link", { name: "Open this page in the OPNsense GUI" }),
  ).toHaveAttribute(
    "href",
    `https://${window.location.hostname}:443/ui/cron#jobs`,
  );
  render(<GuardBanner facts={facts} path="/system_general.php?x=1" />);
  expect(screen.getAllByRole("alert")).toHaveLength(2);
});
