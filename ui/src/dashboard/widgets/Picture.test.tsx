import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { Picture } from "./Picture";

afterEach(() => vi.unstubAllGlobals());

const TRANSLATIONS = {
  title: "Picture",
  nopicture: "No picture was supplied for this system.",
};

test("the box's picture as an image of its type", async () => {
  renderWidget(
    Picture,
    {
      "/api/core/dashboard/picture": JSON.parse(
        recording("core_dashboard_picture").body,
      ) as unknown,
    },
    { translations: TRANSLATIONS },
  );
  const image = await screen.findByRole("img", { name: "Picture" });
  expect(image.getAttribute("src")).toMatch(
    /^data:image\/png;base64,iVBORw0KGgo/,
  );
  expect(Picture.titleVisible).toBe(false);
});

test("none, or one that fails, links to the settings", async () => {
  renderWidget(
    Picture,
    {
      "/api/core/dashboard/picture": JSON.parse(
        recording("core_dashboard_picture_svg").body,
      ) as unknown,
    },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", {
      name: "No picture was supplied for this system.",
    }),
  ).toHaveAttribute("href", "/system_general.php");
});
