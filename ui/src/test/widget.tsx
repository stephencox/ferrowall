// Drawing one dashboard widget in its frame for a test, its endpoints answered with the
// stock answers the server's tests replay (testdata/diagnostics/golden.json, the API's
// recordings) or the test's own.
import { render } from "@testing-library/react";
import type { WidgetProps, WidgetType } from "../dashboard/Widget";
import { WidgetFrame } from "../dashboard/Widget";
import { stubFetch, type Sent } from "./recorded";

interface Golden {
  cases: Array<{ case: { action: string }; answer: unknown }>;
}

const goldens = import.meta.glob<Golden>(
  "../../../crates/ferrowall-api/testdata/diagnostics/golden.json",
  { eager: true, import: "default" },
);

/** The stock answer of `Diagnostics\Api\SystemController::<action>`. */
export function systemAnswer(action: string): unknown {
  const golden = Object.values(goldens)[0];
  const found = golden?.cases.find((entry) => entry.case.action === action);
  if (!found) throw new Error(`no golden answer for ${action}`);
  return found.answer;
}

/** The widget drawn as the manager draws it, `answers` by path: a value, a Response, or a
 * function giving either for each request (the answer changing between ticks).
 * `redraw()` draws it again with other props (a later tick, a narrower width). */
export function renderWidget(
  type: WidgetType,
  answers: Record<string, unknown>,
  props: Partial<WidgetProps> = {},
) {
  const sent = stubFetch((request) => {
    if (!(request.url in answers)) return new Response("", { status: 404 });
    const given = answers[request.url];
    const answer =
      typeof given === "function"
        ? (given as (sent: Sent) => unknown)(request)
        : given;
    return answer instanceof Response
      ? answer
      : new Response(JSON.stringify(answer), { status: 200 });
  });
  const Widget = type.component;
  const tree = (drawn: Partial<WidgetProps>) => (
    <WidgetFrame
      title="widget"
      link=""
      editing={false}
      controls={{
        onRemove: () => undefined,
        onMove: () => undefined,
        onWidth: () => undefined,
      }}
    >
      <Widget
        config={drawn.config ?? {}}
        translations={drawn.translations ?? {}}
        tick={drawn.tick ?? 0}
        w={drawn.w ?? 2}
        width={drawn.width ?? 1000}
        columns={drawn.columns ?? 12}
        onConfig={drawn.onConfig ?? (() => undefined)}
        onTitle={drawn.onTitle ?? (() => undefined)}
      />
    </WidgetFrame>
  );
  const view = render(tree(props));
  const redraw = (more: Partial<WidgetProps>) =>
    view.rerender(tree({ ...props, ...more }));
  return { sent, redraw, ...view };
}
