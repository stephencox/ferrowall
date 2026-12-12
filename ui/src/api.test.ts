import { beforeEach, describe, expect, test, vi } from "vitest";
import { ApiError, browser, call, form } from "./api";
import { forgetAll, peek } from "./lastData";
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

describe("the last-data store", () => {
  beforeEach(forgetAll);

  const search = "/api/cron/settings/search_jobs";
  // A read-only POST that is not a search (READ_POSTS).
  const status = "/api/ipsec/service/status";

  test("a search's answer is kept", async () => {
    stubFetch(() => new Response('{"rows":[]}', { status: 200 }));
    const value = await call("POST", search, { current: 1 });
    expect(peek("POST", search, { current: 1 })).toBe(value);
  });

  test("a GET's answer is not kept, and a GET drops no kept search", async () => {
    stubFetch(() => new Response('{"rows":[]}', { status: 200 }));
    const value = await call("POST", search, { current: 1 });
    await call("GET", "/api/core/firmware/get_options");
    expect(peek("GET", "/api/core/firmware/get_options")).toBeUndefined();
    expect(peek("POST", search, { current: 1 })).toBe(value);
  });

  test("a failed read is not kept", async () => {
    stubFetch(() => new Response('{"x":1}', { status: 500 }));
    await call("POST", search, { current: 1 }).catch(() => {});
    expect(peek("POST", search, { current: 1 })).toBeUndefined();
  });

  async function keepTwo() {
    stubFetch(() => new Response('{"rows":[]}', { status: 200 }));
    await call("POST", status, {});
    await call("POST", search, {});
    expect(peek("POST", status, {})).toBeDefined();
  }

  test("any other POST drops everything, even a failed one", async () => {
    await keepTwo();
    await call("POST", "/api/x/set", {});
    expect(peek("POST", status, {})).toBeUndefined();
    expect(peek("POST", search, {})).toBeUndefined();

    await keepTwo();
    stubFetch(() => new Response("{}", { status: 500 }));
    await call("POST", "/api/x/set", {}).catch(() => {});
    expect(peek("POST", status, {})).toBeUndefined();
    expect(peek("POST", search, {})).toBeUndefined();
  });

  test("a write that ends in an opaque redirect still drops everything", async () => {
    await keepTwo();
    stubFetch(({ url }) =>
      url === "/ferrowall/shell"
        ? new Response('{"user":"limited"}', { status: 200 })
        : opaqueRedirect(),
    );
    await call("POST", "/api/x/set", {}).catch(() => {});
    expect(peek("POST", status, {})).toBeUndefined();
  });

  test("a form POST drops everything", async () => {
    await keepTwo();
    stubFetch(() => new Response("ok", { status: 200 }));
    await form("/legacy.php", { a: "1" });
    expect(peek("POST", status, {})).toBeUndefined();
  });

  test("a form GET is a read: not kept, and it drops nothing", async () => {
    await keepTwo();
    stubFetch(() => new Response("text", { status: 200 }));
    await form("/legacy.php");
    expect(peek("GET", "/legacy.php")).toBeUndefined();
    expect(peek("POST", status, {})).toBeDefined();
    expect(peek("POST", search, {})).toBeDefined();
  });

  function deferredFetch() {
    const resolvers: Array<(r: Response) => void> = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(
        () =>
          new Promise<Response>((resolve) => {
            resolvers.push(resolve);
          }),
      ),
    );
    return resolvers;
  }

  test.each([200, 500])(
    "a write ending with %i drops what was kept while it was out",
    async (ended) => {
      const resolvers = deferredFetch();
      const write = call("POST", "/api/x/set", {}).catch(() => {});
      const read = call("POST", status, {});
      resolvers[1]?.(new Response('{"a":1}', { status: 200 }));
      await read;
      expect(peek("POST", status, {})).toBeDefined();
      resolvers[0]?.(new Response("{}", { status: ended }));
      await write;
      expect(peek("POST", status, {})).toBeUndefined();
    },
  );

  test("a read in flight when a write ends is not kept", async () => {
    const resolvers = deferredFetch();
    const write = call("POST", "/api/x/set", {});
    const read = call("POST", status, {});
    resolvers[0]?.(new Response("{}", { status: 200 }));
    await write;
    resolvers[1]?.(new Response('{"a":1}', { status: 200 }));
    await read;
    expect(peek("POST", status, {})).toBeUndefined();
  });

  test("a form POST to a search URL is a write", async () => {
    await keepTwo();
    stubFetch(() => new Response("ok", { status: 200 }));
    await form("/x/search", { a: "1" });
    expect(peek("POST", status, {})).toBeUndefined();
    expect(peek("POST", search, {})).toBeUndefined();
  });

  test("a read answered after a write was sent is not kept", async () => {
    const resolvers: Array<(r: Response) => void> = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(
        () =>
          new Promise<Response>((resolve) => {
            resolvers.push(resolve);
          }),
      ),
    );
    const read = call("POST", search, { current: 1 });
    const write = call("POST", "/api/x/set", {});
    resolvers[0]?.(new Response('{"rows":["old"]}', { status: 200 }));
    await read;
    expect(peek("POST", search, { current: 1 })).toBeUndefined();
    resolvers[1]?.(new Response("{}", { status: 200 }));
    await write;
    expect(peek("POST", search, { current: 1 })).toBeUndefined();
  });
});
