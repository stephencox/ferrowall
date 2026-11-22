import { render, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { stubFetch } from "../test/recorded";
import { FirewallRuleLookup } from "./firewall_rule_lookup";

interface Case {
  fetch: string;
  location: string | null;
}

const recorded = import.meta.glob<Case>(
  "../../../crates/ferrowall-api/testdata/legacy/rule_lookup_*.json",
  { eager: true, import: "default" },
);

const stock = (name: string) => {
  const found =
    recorded[
      `../../../crates/ferrowall-api/testdata/legacy/rule_lookup_${name}.json`
    ];
  if (!found) throw new Error(`no recording rule_lookup_${name}`);
  return found;
};

afterEach(() => vi.unstubAllGlobals());

test("a rule's id goes to the page the stock lookup redirects to", async () => {
  const found = stock("legacy");
  window.history.replaceState({}, "", `/${found.fetch}`);
  const sent = stubFetch(
    () =>
      new Response(JSON.stringify({ location: found.location }), {
        status: 200,
      }),
  );
  render(<FirewallRuleLookup />);
  await waitFor(() =>
    expect(`${window.location.pathname}${window.location.hash}`).toBe(
      found.location,
    ),
  );
  expect(sent[0]?.url).toBe(
    `/ferrowall/www/firewall_rule_lookup.php${new URL(found.fetch, "http://x").search}`,
  );
});

test("an unknown id closes the window, as the stock page's script does", async () => {
  const found = stock("unknown");
  window.history.replaceState({}, "", `/${found.fetch}`);
  const close = vi.fn();
  vi.stubGlobal("close", close);
  stubFetch(
    () => new Response(JSON.stringify({ location: null }), { status: 200 }),
  );
  render(<FirewallRuleLookup />);
  await waitFor(() => expect(close).toHaveBeenCalled());
});
