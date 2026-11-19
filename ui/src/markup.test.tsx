import { render } from "@testing-library/react";
import { expect, test } from "vitest";
import { Markup } from "./markup";

test("a changelog's markup shows, with only safe elements and links", () => {
  const { container } = render(
    <Markup
      html={
        '<h1>26.7.1</h1><p>Fixed <b>this</b> &amp; <a href="https://opnsense.org/x" onclick="evil()">that</a>.</p>' +
        '<ul><li>one</li></ul><script>evil()</script><img src="x" onerror="evil()">' +
        '<a href="javascript:evil()">bad</a><p style="color:red" class="x">styled</p>'
      }
    />,
  );
  expect(container.innerHTML).toBe(
    '<div><h1>26.7.1</h1><p>Fixed <b>this</b> &amp; <a href="https://opnsense.org/x" target="_blank" rel="noopener noreferrer">that</a>.</p>' +
      "<ul><li>one</li></ul><a>bad</a><p>styled</p></div>",
  );
});
