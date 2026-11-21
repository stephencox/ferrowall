import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import {
  InterfacesWireless,
  InterfacesWirelessEdit,
} from "./interfaces_wireless";

const LIST = "/ferrowall/www/interfaces_wireless.php";
const EDIT = "/ferrowall/www/interfaces_wireless_edit.php";

const list = {
  clones: [
    {
      id: 0,
      cloneif: "wtap0_wlan1",
      mode: "Ad-hoc (IBSS)",
      descr: "Lab radio",
    },
    { id: 1, cloneif: "wtap0_wlan2", mode: "Ad-hoc (IBSS)", descr: "Spare" },
  ],
};

const edit = {
  clones: [
    { if: "wtap0", cloneif: "wtap0_wlan1", mode: "adhoc", descr: "Lab radio" },
  ],
  new: { if: "", cloneif: "", mode: "bss", descr: "" },
  radios: ["wtap1", "wtap0"],
  modes: [
    ["bss", "Infrastructure (BSS)"],
    ["adhoc", "Ad-hoc (IBSS)"],
    ["hostap", "Access Point"],
  ],
};

function serve(answer: unknown = { result: "saved", savemsg: null }) {
  return stubFetch(({ url, method }) => {
    if (method === "GET" && url === LIST)
      return new Response(JSON.stringify(list));
    if (method === "GET" && url === EDIT)
      return new Response(JSON.stringify(edit));
    if (method === "POST") return new Response(JSON.stringify(answer));
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  JSON.parse(
    sent
      .filter((request) => request.url === url && request.method === "POST")
      .at(-1)?.body ?? "{}",
  ) as Record<string, unknown>;

beforeEach(() =>
  window.history.replaceState({}, "", "/interfaces_wireless.php"),
);

test("the wireless pages add and delete a clone", async () => {
  const sent = serve();
  const { unmount } = render(<InterfacesWireless />);
  const row = (await screen.findByText("wtap0_wlan2")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText("Spare")).toBeVisible();
  expect(within(row).getByText("Ad-hoc (IBSS)")).toBeVisible();
  expect(within(row).getByRole("link", { name: "Edit" })).toHaveAttribute(
    "href",
    "/interfaces_wireless_edit.php?id=1",
  );
  expect(screen.getByRole("link", { name: "Add" })).toHaveAttribute(
    "href",
    "/interfaces_wireless_edit.php",
  );
  // The stock page asks first, then posts the hidden form.
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText(
      "Do you really want to delete this wireless clone?",
    ),
  ).toBeVisible();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posted(sent, LIST)).toEqual({ action: "del", id: "1" }),
  );
  unmount();

  window.history.replaceState({}, "", "/interfaces_wireless_edit.php");
  render(<InterfacesWirelessEdit />);
  const parent = await screen.findByLabelText("Parent interface");
  expect(
    within(parent)
      .getAllByRole("option")
      .map((option) => option.textContent),
  ).toEqual(["wtap1", "wtap0"]);
  await userEvent.selectOptions(parent, "wtap0");
  await userEvent.type(screen.getByLabelText("Description"), "Second");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(posted(sent, EDIT)).toEqual({
      if: "wtap0",
      descr: "Second",
      mode: "bss",
      cloneif: "",
      Submit: "Save",
    }),
  );
  // Saved: back to the list, as the page's redirect.
  await waitFor(() =>
    expect(window.location.pathname).toBe("/interfaces_wireless.php"),
  );
});

test("editing a clone keeps its id and shows the page's errors", async () => {
  const sent = serve({
    result: "failed",
    input_errors: [
      "This wireless clone cannot be modified because it is still assigned as an interface.",
    ],
  });
  window.history.replaceState({}, "", "/interfaces_wireless_edit.php?id=0");
  render(<InterfacesWirelessEdit />);
  expect(await screen.findByLabelText("Description")).toHaveValue("Lab radio");
  await userEvent.selectOptions(
    screen.getByLabelText("Parent interface"),
    "wtap1",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText(
      "This wireless clone cannot be modified because it is still assigned as an interface.",
    ),
  ).toBeVisible();
  expect(posted(sent, EDIT)).toEqual({
    if: "wtap1",
    descr: "Lab radio",
    mode: "adhoc",
    cloneif: "wtap0_wlan1",
    id: "0",
    Submit: "Save",
  });
  expect(window.location.search).toBe("?id=0");
});
