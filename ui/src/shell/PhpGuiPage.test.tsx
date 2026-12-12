import { render } from "@testing-library/react";
import { expect, test } from "vitest";
import { PhpGuiPage } from "./PhpGuiPage";

test("the placeholder marks itself for the timing script", () => {
  const { container } = render(<PhpGuiPage url="/system_foo.php" />);
  expect(container.querySelector("[data-php-gui]")).not.toBeNull();
});
