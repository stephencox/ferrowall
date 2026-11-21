import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { TrafficShaper } from "./index";
import { TrafficShaperStatistics } from "./statistics";

const API = "/api/trafficshaper/";
const PIPE = "00000000-0000-4000-8000-000000000001";
const QUEUE = "00000000-0000-4000-8000-000000000002";

/** A recorded answer, its masked uuids given back in order. */
function answer(name: string, uuids: string[] = [PIPE, QUEUE]) {
  let body = recording(`trafficshaper_${name}`).body;
  for (const uuid of uuids) body = body.replace("<uuid>", uuid);
  return new Response(body, { status: 200 });
}

function serve() {
  return stubFetch(({ url, method }) => {
    const path = url.replace(/\/$/, "");
    for (const form of ["dialogPipe", "dialogQueue", "dialogRule"]) {
      if (path === `/ferrowall/forms/OPNsense/TrafficShaper/${form}`)
        return new Response(
          JSON.stringify(recordedForm(`OPNsense/TrafficShaper/${form}`)),
          { status: 200 },
        );
      if (
        path.startsWith(`/ferrowall/forms/OPNsense/TrafficShaper/${form}/grid`)
      )
        return new Response(
          JSON.stringify(
            recordedForm(`OPNsense/TrafficShaper/${form}`, "grid"),
          ),
          { status: 200 },
        );
    }
    if (path === `${API}settings/search_pipes` && method === "POST")
      return answer("search_pipes_phrase", [PIPE]);
    if (path === `${API}settings/search_queues` && method === "POST")
      return answer("search_queues", [QUEUE, PIPE]);
    if (path === `${API}settings/search_rules` && method === "POST")
      return answer("search_rules", [QUEUE, QUEUE]);
    if (path === `${API}settings/get_pipe/${PIPE}`)
      return answer("get_pipe", [PIPE, QUEUE]);
    if (path === `${API}settings/set_pipe/${PIPE}` && method === "POST")
      return answer("set_pipe");
    if (path === `${API}service/reconfigure` && method === "POST")
      return answer("reconfigure");
    if (path === `${API}service/flushreload` && method === "POST")
      return new Response(JSON.stringify({ status: "OK" }), { status: 200 });
    if (path === `${API}service/statistics`)
      return answer("statistics", [PIPE, QUEUE, QUEUE]);
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  sent.filter(
    (request) =>
      request.url.replace(/\/$/, "") === url && request.method === "POST",
  );

beforeEach(() => window.history.replaceState({}, "", "/ui/trafficshaper"));

/** The text in the tab shown: every tab's grid is there, the others hidden. */
const shown = (text: string) =>
  waitFor(() => {
    const found = screen
      .getAllByText(text)
      .filter((element) => !element.closest("[hidden]"));
    expect(found).not.toHaveLength(0);
    return found[0] as HTMLElement;
  });

test("the shaper tabs list, edit and apply", async () => {
  const sent = serve();
  render(<TrafficShaper />);
  const pipe = (await shown("lab pipe renamed")).closest("tr");
  if (!pipe) throw new Error("no row");
  await userEvent.click(within(pipe).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog", { name: "Edit pipe" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(posted(sent, `${API}settings/set_pipe/${PIPE}`)).toHaveLength(1),
  );

  await userEvent.click(screen.getByRole("tab", { name: "Queues" }));
  expect(await shown("lab queue")).toBeVisible();
  expect(window.location.hash).toBe("#queues");
  await userEvent.click(screen.getByRole("tab", { name: "Rules" }));
  expect(await shown("lab rule")).toBeVisible();

  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}service/reconfigure`)).toHaveLength(1),
  );
  // Reset flushes and reloads, once asked.
  await userEvent.click(screen.getByRole("button", { name: "Reset" }));
  const ask = await screen.findByRole("dialog", { name: "Flush" });
  expect(posted(sent, `${API}service/flushreload`)).toHaveLength(0);
  await userEvent.click(within(ask).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posted(sent, `${API}service/flushreload`)).toHaveLength(1),
  );
});

test("the shaper status lists pipes", async () => {
  serve();
  render(<TrafficShaperStatistics />);
  const pipe = (await screen.findByText("lab pipe renamed")).closest("tr");
  if (!pipe) throw new Error("no row");
  expect(within(pipe).getByText("10000")).toBeVisible();
  expect(within(pipe).getByText(/1\.000 Gbit\/s/)).toBeVisible();
  // A queue under its pipe, and its rule once rules are shown.
  expect(screen.getByText("10000.10000")).toBeVisible();
  expect(screen.queryByText("lab rule")).toBeNull();
  await userEvent.click(screen.getByLabelText("Show rules"));
  expect(await screen.findByText("lab rule")).toBeVisible();
});
