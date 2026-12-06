// Drawing one dashboard widget in its frame for a test, its endpoints answered with the
// stock answers the server's tests replay (testdata/diagnostics/golden.json, the API's
// recordings) or the test's own.
import { render } from "@testing-library/react";
import type { WidgetProps, WidgetType } from "../dashboard/Widget";
import { WidgetFrame } from "../dashboard/Widget";
import { stubFetch } from "./recorded";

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

/** The widget drawn as the manager draws it, `answers` by path (a function for a failure). */
export function renderWidget(
  type: WidgetType,
  answers: Record<string, unknown>,
  props: Partial<WidgetProps> = {},
) {
  const sent = stubFetch(({ url }) => {
    if (!(url in answers)) return new Response("", { status: 404 });
    const answer = answers[url];
    return answer instanceof Response
      ? answer
      : new Response(JSON.stringify(answer), { status: 200 });
  });
  const Widget = type.component;
  const view = render(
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
        config={props.config ?? {}}
        translations={props.translations ?? {}}
        tick={props.tick ?? 0}
        w={props.w ?? 2}
        onConfig={props.onConfig ?? (() => undefined)}
      />
    </WidgetFrame>,
  );
  return { sent, ...view };
}
