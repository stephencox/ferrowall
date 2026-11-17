import { describe, expect, test, vi } from "vitest";
import { ApiError, browser, call } from "./api";
import { answer, opaqueRedirect, recording, stubFetch } from "./test/recorded";

function setToken(token: string) {
  document.head.innerHTML = `<meta name="csrf-token" content="${token}">`;
}

describe("call", () => {
  test("a post carries the CSRF token", async () => {
    setToken("token-1");
    const sent = stubFetch(() => answer("cron_add_invalid"));
    await call("POST", "/api/cron/settings/add_job", { job: {} });
    expect(sent[0]?.headers.get("X-CSRFToken")).toBe("token-1");
    expect(sent[0]?.headers.get("Content-Type")).toBe("application/json");
    expect(sent[0]?.body).toBe('{"job":{}}');
  });

  test("a get sends no token and no body", async () => {
    setToken("token-1");
    const sent = stubFetch(() => answer("cron_get"));
    const value = await call<Record<string, unknown>>(
      "GET",
      "/api/cron/settings/get",
    );
    expect(sent[0]?.headers.has("X-CSRFToken")).toBe(false);
    expect(sent[0]?.body).toBeUndefined();
    expect(value).toEqual(JSON.parse(recording("cron_get").body));
  });

  test("a signed-out answer goes to the login page and back", async () => {
    window.history.replaceState(null, "", "/ui/core/firmware?x=1#status");
    for (const signedOut of [opaqueRedirect, () => answer("api_key_bad")]) {
      const assign = vi.spyOn(browser, "assign").mockImplementation(() => {});
      stubFetch(signedOut);
      const pending = call("GET", "/api/core/firmware/status");
      const settled = await Promise.race([
        pending.then(
          () => "settled",
          () => "settled",
        ),
        new Promise((resolve) => setTimeout(() => resolve("pending"), 20)),
      ]);
      expect(settled).toBe("pending");
      expect(assign).toHaveBeenCalledWith(
        "/?url=%2Fui%2Fcore%2Ffirmware%3Fx%3D1%23status",
      );
      assign.mockRestore();
    }
  });

  test("a call the ACL refuses while signed in is an error, not a trip to the login page", async () => {
    const assign = vi.spyOn(browser, "assign").mockImplementation(() => {});
    const sent = stubFetch(({ url }) =>
      url === "/ferrowall/shell"
        ? new Response('{"user":"limited"}', { status: 200 })
        : opaqueRedirect(),
    );
    const error = await call("GET", "/api/core/firmware/status").catch(
      (error: unknown) => error,
    );
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).status).toBe(403);
    expect(assign).not.toHaveBeenCalled();
    expect(sent.map(({ url }) => url)).toEqual([
      "/api/core/firmware/status",
      "/ferrowall/shell",
    ]);
  });

  test("an error answer throws with its status", async () => {
    stubFetch(() => answer("api_session_no_csrf"));
    const error = await call("POST", "/api/cron/settings/set", {}).catch(
      (error: unknown) => error,
    );
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).status).toBe(403);
  });
});
