import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { CrashReporter } from "./crash_reporter";

const PAGE = "/ferrowall/www/crash_reporter.php";

const crashed = {
  has_crashed: true,
  is_prod: true,
  message: "An issue was detected.",
  pconfig: { Email: "me@example.org" },
  reports: [
    {
      title: "System Information",
      content: "FreeBSD 15.1 amd64\nOPNsense 26.7",
    },
    { title: "/var/crash/textdump.tar.0", content: "panic: boom" },
  ],
};

function serve(first: unknown, after: unknown) {
  return stubFetch(({ url, method }) => {
    if (url !== PAGE) return new Response("", { status: 404 });
    return new Response(JSON.stringify(method === "GET" ? first : after), {
      status: 200,
    });
  });
}

const posted = (sent: Sent[]) =>
  sent
    .filter(({ method }) => method === "POST")
    .map(({ body }) => JSON.parse(body ?? "{}") as unknown);

test("a crash shows its reports and submits them with the contact", async () => {
  const sent = serve(crashed, {
    ...crashed,
    has_crashed: false,
    message: "Thank you for submitting this crash report.",
    reports: [],
    failed_steps: [],
  });
  render(<CrashReporter />);
  expect(await screen.findByText("An issue was detected.")).toBeVisible();
  expect(
    screen.getByText(
      "Would you like to submit this crash report to the developers?",
    ),
  ).toBeVisible();
  expect(screen.getByText("panic: boom")).toBeVisible();
  expect(screen.getByText("/var/crash/textdump.tar.0:")).toBeVisible();
  expect(screen.getByPlaceholderText("your@email.com")).toHaveValue(
    "me@example.org",
  );
  await userEvent.type(
    screen.getByPlaceholderText(
      "A short problem description or steps to reproduce.",
    ),
    "It broke.",
  );
  await userEvent.click(
    screen.getByRole("button", { name: "Submit this report" }),
  );
  expect(
    await screen.findByText("Thank you for submitting this crash report."),
  ).toBeVisible();
  expect(posted(sent)).toEqual([
    { Submit: "yes", Email: "me@example.org", Desc: "It broke." },
  ]);
  expect(screen.getByRole("button", { name: "Report an issue" })).toBeVisible();
});

test("dismissing and reporting post the page's choices", async () => {
  const sent = serve(crashed, {
    has_crashed: false,
    is_prod: true,
    message: "Please consider submitting a crash report if the error persists.",
    pconfig: { Submit: "no", Email: "me@example.org", Desc: "" },
    reports: [],
    failed_steps: [],
  });
  render(<CrashReporter />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Dismiss this report" }),
  );
  expect(
    await screen.findByText(
      "Please consider submitting a crash report if the error persists.",
    ),
  ).toBeVisible();
  await userEvent.click(
    screen.getByRole("button", { name: "Report an issue" }),
  );
  await waitFor(() =>
    expect(posted(sent)).toEqual([
      { Submit: "no", Email: "me@example.org", Desc: "" },
      { Submit: "new", Email: "me@example.org" },
    ]),
  );
});

test("a development deployment shows the reports without the form", async () => {
  serve(
    {
      ...crashed,
      is_prod: false,
      message:
        "Development deployment is configured so crash reports cannot be sent.",
    },
    {},
  );
  render(<CrashReporter />);
  expect(
    await screen.findByText(
      "Development deployment is configured so crash reports cannot be sent.",
    ),
  ).toBeVisible();
  expect(
    screen.queryByRole("button", { name: "Submit this report" }),
  ).toBeNull();
  expect(
    screen.getByRole("button", { name: "Dismiss this report" }),
  ).toBeVisible();
  expect(screen.getByText("panic: boom")).toBeVisible();
});

test("a refused submit shows why", async () => {
  serve(crashed, {
    result: "failed",
    input_errors: [
      "User readonly denied for write access (user-config-readonly set)",
    ],
  });
  render(<CrashReporter />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Submit this report" }),
  );
  expect(
    await screen.findByText(
      "User readonly denied for write access (user-config-readonly set)",
    ),
  ).toBeVisible();
  // The report stays as it was.
  expect(screen.getByText("panic: boom")).toBeVisible();
});
