import { test } from "node:test";
import assert from "node:assert/strict";
import { apiCompare, compareAnswers } from "../src/api-compare.js";
import { mayWrite } from "../src/api.js";

test("escaped PHP equals raw ferrowall", () => {
  assert.deepEqual(apiCompare('{"a":"&lt;b&gt;"}', '{"a":"<b>"}'), []);
});

test("escaped answers on both sides are equal", () => {
  // Both GUIs escape for a session client; an API key client gets both raw.
  assert.deepEqual(apiCompare('{"a":"x &amp; y"}', '{"a":"x &amp; y"}'), []);
  assert.deepEqual(apiCompare('{"a":"x & y"}', '{"a":"x & y"}'), []);
});

test("key order is a difference", () => {
  assert.equal(apiCompare('{"a":1,"b":2}', '{"b":2,"a":1}').length, 1);
});

test("key order is kept for numeric keys", () => {
  assert.equal(apiCompare('{"10":1,"2":2}', '{"2":2,"10":1}').length, 1);
});

test("number equals its string", () => {
  assert.deepEqual(apiCompare('{"a":"1"}', '{"a":1}'), []);
});

test("a missing key is a difference", () => {
  assert.equal(apiCompare('{"a":1,"b":2}', '{"a":1}').length, 1);
});

test("an empty list is not an empty object", () => {
  assert.equal(apiCompare('{"a":[]}', '{"a":{}}').length, 1);
});

test("masked paths may differ", () => {
  assert.deepEqual(
    apiCompare(
      '{"duids":{"uuid":"00:04:aa"}}',
      '{"duids":{"uuid":"00:04:bb"}}',
      { values: [".duids.uuid"] },
    ),
    [],
  );
});

test("a live answer is compared by shape", () => {
  const live = { shape: true };
  assert.deepEqual(
    apiCompare(
      '{"rows":[{"pkts":[1,2]}]}',
      '{"rows":[{"pkts":[5,9]},{"pkts":[1,1]}]}',
      live,
    ),
    [],
  );
  assert.equal(
    apiCompare(
      '{"rows":[{"pkts":[1,2]}]}',
      '{"rows":[{"packets":[1,2]}]}',
      live,
    ).length,
    1,
  );
  assert.equal(
    apiCompare(
      '{"rows":[{"pkts":[1,2]}]}',
      '{"rows":[{"pkts":{"in":1}}]}',
      live,
    ).length,
    1,
  );
});

test("a live list's entry is held to the stock entries of its kind", () => {
  // The firewall log: a TCP entry has tcpflags, a UDP one does not; the entries read a
  // moment apart need not be the same ones.
  const log = { shape: true, kind: "proto" };
  const php =
    '[{"proto":"tcp","tcpflags":"S"},{"proto":"udp"},{"proto":"udp","x":1}]';
  assert.deepEqual(
    apiCompare(php, '[{"proto":"udp"},{"proto":"tcp","tcpflags":"A"}]', log),
    [],
  );
  // a TCP entry without its flags doesn't pass for a UDP one
  assert.equal(apiCompare(php, '[{"proto":"tcp"}]', log).length, 1);
  assert.equal(apiCompare(php, '[{"proto":"udp","extra":1}]', log).length, 1);
  // a kind stock didn't list this time is held to any stock entry
  assert.deepEqual(apiCompare(php, '[{"proto":"icmp"}]', log), []);
  // without a kind, every entry is held to the first stock entry
  assert.equal(apiCompare(php, '[{"proto":"udp"}]', { shape: true }).length, 1);
});

test("null answers compare like any value", () => {
  assert.deepEqual(apiCompare("null", "null"), []);
  assert.equal(apiCompare("null", '{"a":1}').length, 1);
});

test("an answer that is not JSON is compared as text", () => {
  assert.deepEqual(apiCompare("<html>404</html>", "<html>404</html>"), []);
  assert.equal(apiCompare("<html>404</html>", '{"status":404}').length, 1);
});

test("an empty live list does not match a full one", () => {
  assert.equal(
    apiCompare('{"rows":[{"pid":1}]}', '{"rows":[]}', { shape: true }).length,
    1,
  );
  assert.equal(
    apiCompare('{"rows":[]}', '{"rows":[{"pid":1}]}', { shape: true }).length,
    1,
  );
});

test("the same body with another HTTP status is a difference", () => {
  const body = '{"errorMessage":"Endpoint not found"}';
  assert.deepEqual(
    compareAnswers({ status: 404, text: body }, { status: 404, text: body }),
    [],
  );
  assert.equal(
    compareAnswers({ status: 404, text: body }, { status: 200, text: body })
      .length,
    1,
  );
});

test("a set with a POST that is not a search may write config", () => {
  assert.equal(mayWrite([["POST", "/api/kea/dhcpv6/add_subnet", {}]]), true);
  assert.equal(
    mayWrite([
      ["POST", "/api/cron/settings/search_jobs", {}],
      ["GET", "/api/cron/settings/get"],
    ]),
    false,
  );
});

test("entries of a live list may hold lists that are empty in some of them", () => {
  const answer = '{"rows":[{"size":[1]},{"size":[]}]}';
  assert.deepEqual(apiCompare(answer, answer, { shape: true }), []);
});

test("a key mask lets that field's value differ wherever it is", () => {
  const php =
    '{"rows":[{"name":"a","eval_nomatch":"43"},{"name":"b","eval_nomatch":"7"}]}';
  const rust =
    '{"rows":[{"name":"a","eval_nomatch":"18"},{"name":"b","eval_nomatch":"9"}]}';
  assert.deepEqual(apiCompare(php, rust, { keys: ["eval_nomatch"] }), []);
  // The other fields still count, and the key must still be there (in each row).
  assert.equal(
    apiCompare(php, rust.replace('"b"', '"c"'), { keys: ["eval_nomatch"] })
      .length,
    1,
  );
  assert.equal(
    apiCompare(php, '{"rows":[{"name":"a"},{"name":"b"}]}', {
      keys: ["eval_nomatch"],
    }).length,
    2,
  );
});

test("a list mask compares that live list by its entries' shape only", () => {
  // A list of mixed entries (a pipe, then a queue), each with a live list of flows.
  const php =
    '{"items":[{"pipe":"1","flows":[{"bytes":"5"}]},{"queue":"1.1","flows":[]}]}';
  const rust =
    '{"items":[{"pipe":"1","flows":[]},{"queue":"1.1","flows":[{"bytes":"9"},{"bytes":"2"}]}]}';
  assert.deepEqual(apiCompare(php, rust, { lists: ["flows"] }), []);
  // The other entries still compare one by one: a queue where the pipe was is a difference.
  assert.equal(
    apiCompare(php, rust.replace('"pipe"', '"queue"'), { lists: ["flows"] })
      .length,
    1,
  );
  // An entry of the live list must still look like the stock one, when there is one.
  assert.equal(
    apiCompare(php, rust.replace('{"bytes":"9"}', '{"size":"9"}'), {
      lists: ["flows"],
    }).length,
    0,
  );
  assert.equal(
    apiCompare('{"flows":[{"bytes":"5"}]}', '{"flows":[{"size":"9"}]}', {
      lists: ["flows"],
    }).length,
    1,
  );
});

test("a map mask compares a map keyed by live data by its values' shape only", () => {
  // Unbound's top domains: the domains and their order move with the box's own queries.
  const php =
    '{"total":9,"top":{"a.":{"total":5,"pcnt":"55.6"},"b.":{"total":4,"pcnt":"44.4"}}}';
  const rust =
    '{"total":9,"top":{"c.":{"total":6,"pcnt":"60.0"},"a.":{"total":4,"pcnt":"40.0"}}}';
  assert.deepEqual(apiCompare(php, rust, { maps: ["top"], shape: true }), []);
  // Each value must still look like the stock ones.
  assert.equal(
    apiCompare(php, rust.replace('"pcnt":"60.0"', '"share":"60.0"'), {
      maps: ["top"],
      shape: true,
    }).length,
    1,
  );
  // A map empty on one side only is a difference.
  assert.equal(
    apiCompare(php, '{"total":9,"top":[]}', { maps: ["top"], shape: true })
      .length,
    1,
  );
});
