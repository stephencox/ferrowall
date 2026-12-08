import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget } from "../../test/widget";
import { Announcements } from "./Announcements";

afterEach(() => vi.unstubAllGlobals());

// Never the box's own feed: its configd action fetches opnsense.org.
const PATH = "/api/core/dashboard/product_info_feed";
const TRANSLATIONS = {
  title: "Announcements",
  no_feed: "Unable to contact information feed.",
};
const item = {
  title: "OPNsense 26.7.11 released",
  description: "Fixes &amp; more",
  link: "https://example.test/26.7.11",
  pubDate: "Tue, 08 Dec 2026 10:00:00 +0000",
  guid: "g1",
};

test("each item as stock shows it", async () => {
  renderWidget(
    Announcements,
    { [PATH]: { items: [item] } },
    {
      translations: TRANSLATIONS,
    },
  );
  expect(await screen.findByText("OPNsense 26.7.11 released")).toBeVisible();
  const date = screen.getByRole("link", { name: item.pubDate });
  expect(date).toHaveAttribute("href", item.link);
  expect(date).toHaveAttribute("target", "_new");
  // The feed's page gets no hold on the admin's tab, nor its address.
  expect(date).toHaveAttribute("rel", "noopener noreferrer");
  expect(screen.getByText("Fixes & more")).toBeVisible();
  expect(Announcements.tickTimeout).toBe(3600);
  expect(Announcements.maxHeight).toBe(350);
});

test("a description's markup shows as its text", async () => {
  const { container } = renderWidget(
    Announcements,
    {
      [PATH]: {
        items: [
          {
            ...item,
            description: "&lt;p&gt;Hi &lt;b&gt;there&lt;/b&gt;&lt;/p&gt;",
          },
        ],
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("Hi there")).toBeVisible();
  expect(container.querySelector("section p, section b")).toBeNull();
});

test("no items says the feed is unreachable", async () => {
  renderWidget(
    Announcements,
    { [PATH]: { items: [] } },
    {
      translations: TRANSLATIONS,
    },
  );
  expect(
    await screen.findByText("Unable to contact information feed."),
  ).toBeVisible();
});
