import assert from "node:assert/strict";
import test from "node:test";
import { fontsOf, fontsOfPages, isFontInstalled } from "../src/lib/fonts.ts";

const text = (id, fontFamily, extra = {}) => ({ id, visible: true, children: [], text: { fontFamily, styledSegments: [], ...extra } });
const page = (...children) => ({ id: "page", visible: true, children });

test("the fonts of a page count its visible texts, including the styled parts", () => {
  const fonts = fontsOf(page(
    text("1", "Geist"), text("2", "Geist", { styledSegments: [{ fontFamily: "Roboto" }, { fontFamily: null }, { fontFamily: "Roboto" }] }),
    { ...text("3", "Montserrat"), visible: false }, { id: "4", visible: false, children: [text("5", "Montserrat")] },
  ));
  assert.deepEqual(fonts.map(({ family, layers }) => [family, layers]), [["Geist", 2], ["Roboto", 1]]);
  const together = fontsOfPages([page(text("1", "Geist")), page(text("2", "Inter"), text("3", "Inter"), text("4", "Geist"), text("5", "Geist"))]);
  assert.deepEqual(together.map(({ family, layers }) => [family, layers]), [["Geist", 3], ["Inter", 2]]);
});

test("a font that measures like the generic one is not installed", () => {
  const installed = { Geist: 500, Courier: 700 };
  // The browser uses the first family of the list that it finds.
  const measure = (_, font) => {
    const families = font.slice("72px ".length).split(", ").map((name) => name.replaceAll('"', ""));
    return { monospace: 700, serif: 400, ...installed }[families.find((name) => name in { monospace: 1, serif: 1, ...installed })];
  };
  assert.equal(isFontInstalled("Geist", measure), true);
  assert.equal(isFontInstalled("Courier", measure), true, "as wide as the generic monospace font");
  assert.equal(isFontInstalled("Montserrat", measure), false);
});
