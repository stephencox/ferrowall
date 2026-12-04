import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { form, ServicesOpendns } from "./services_opendns";

const PAGE = "/ferrowall/www/services_opendns.php";

const page = {
  pconfig: {
    enable: false,
    standalone: false,
    username: "lab-opendns",
    password: "masked-password",
    host: "lab-net",
  },
};

function serve(answer: unknown) {
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(JSON.stringify(page), { status: 200 });
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify(answer), { status: 200 });
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) =>
  sent
    .filter(({ url, method }) => url === PAGE && method === "POST")
    .map(({ body }) => JSON.parse(body ?? "{}") as Record<string, string>);

test("Save posts the account as the stock form does", async () => {
  const sent = serve({
    result: "saved",
    savemsg: "The changes have been applied successfully.",
  });
  render(<ServicesOpendns />);
  expect(await screen.findByLabelText("username")).toHaveValue("lab-opendns");
  await userEvent.click(
    screen.getByLabelText("Filter DNS requests using OpenDNS"),
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText("The changes have been applied successfully."),
  ).toBeVisible();
  expect(posted(sent)[0]).toEqual({
    enable: "yes",
    username: "lab-opendns",
    password: "masked-password",
    host: "lab-net",
    submit: "Save",
  });
});

test("Test/Update shows each answer line, a check for good", async () => {
  const sent = serve({
    result: "tested",
    input_errors: [],
    test_results: ["good 192.0.2.1", "badauth", ""],
  });
  render(<ServicesOpendns />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Test/Update" }),
  );
  const result = (await screen.findByText("Test result")).closest("tr");
  if (!result) throw new Error("no result row");
  expect(within(result).getByText("good 192.0.2.1")).toBeVisible();
  expect(within(result).getByText("badauth")).toBeVisible();
  expect(within(result).getAllByTestId("CheckIcon")).toHaveLength(1);
  expect(within(result).getAllByTestId("CloseIcon")).toHaveLength(1);
  await waitFor(() => expect(posted(sent)[0]?.test).toBe("Test/Update"));
});

test("an unticked box is left out of the form", () => {
  const body = form(
    {
      enable: false,
      standalone: true,
      username: "u",
      password: "p",
      host: "h",
    },
    false,
  );
  expect(body).toEqual({
    standalone: "yes",
    username: "u",
    password: "p",
    host: "h",
    submit: "Save",
  });
});
