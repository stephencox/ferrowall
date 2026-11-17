import { render } from "@testing-library/react";
import { expect, test } from "vitest";
import { Markup } from "./markup";

function html(text: string) {
  return render(<Markup html={text} />).container.innerHTML;
}

test("help markup keeps links and drops scripts", () => {
  expect(
    html('See <a href="/ui/core/hasync_status">the status</a>, <b>now</b>.'),
  ).toBe('See <a href="/ui/core/hasync_status">the status</a>, <b>now</b>.');
  expect(html('<a href="https://docs.opnsense.org/">docs</a>')).toBe(
    '<a href="https://docs.opnsense.org/" target="_blank" rel="noopener noreferrer">docs</a>',
  );
  expect(html("one<br/>two")).toBe("one<br>two");
  expect(html("<script>alert(1)</script>after")).toBe("after");
  expect(html("a<script>alert(1)</script>b<style>p{}</style>c")).toBe("abc");
  expect(html('<a href="javascript:alert(1)">x</a>')).toBe("x");
  expect(html('<b onclick="alert(1)" style="color:red">bold</b>')).toBe(
    "<b>bold</b>",
  );
  expect(html('<img src=x onerror="alert(1)">text')).toBe("text");
  expect(html("<div><i>kept</i></div>")).toBe("<i>kept</i>");
  expect(html("a &amp; b &lt;c&gt;")).toBe("a &amp; b &lt;c&gt;");
});
