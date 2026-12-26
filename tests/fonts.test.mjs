import assert from "node:assert/strict";
import test from "node:test";
import { fontsOf, fontsOfPages, isFontInstalled, isFontMissing, replacementOf, textBatches } from "../src/lib/fonts.ts";
import { fontStack, layoutText, nativeLayout, registerTypography } from "../src/lib/textLayout.ts";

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

test("native widths, visual runs and fallback follow the text and its width through patches", () => {
  const original = { ...text("1", "Arial", { characters: "A文 abc", fontWeight: 400,
    styledSegments: [{ start: 3, end: 6, fontWeight: 700 }] }), width: 80 };
  const boxes = [...textBatches([page(original)])][0];
  registerTypography(boxes, {
    families: [{ family: "Arial", missing: true, resolved: "Arimo", bundled: false }],
    layouts: [[
      { width: 34, runs: [
        { start: 0, end: 1, width: 14, style: null },
        { start: 1, end: 3, width: 20, style: null, fallback: "Noto Sans SC" },
      ] },
      { width: 30, runs: [{ start: 3, end: 6, width: 30, rtl: true, style: 0 }] },
    ]],
  });
  const lines = layoutText(original.text, 80, () => assert.fail("must not remeasure in the window"));
  assert.deepEqual(lines.map((line) => line.width), [34, 30]);
  assert.equal(lines[0].runs[1].text, "文 ");
  assert.equal(lines[0].runs[1].style.fontFamily, "Noto Sans SC");
  assert.equal(lines[1].runs[0].style.fontWeight, 700);
  assert.equal(lines[1].runs[0].rtl, true);
  assert.equal(isFontMissing("Arial"), true);
  assert.equal(replacementOf("Arial"), "Arimo");
  const [use] = fontsOfPages([page(original)]);
  assert.equal(replacementOf(use.family, use.sources), "Arimo · Noto Sans SC");
  assert.match(fontStack("Arial"), /^"Arimo"/);
  assert.equal(original.text.fontFamily, "Arial");
  assert.equal(nativeLayout(original.text, 100), undefined);
  assert.equal(nativeLayout({ ...original.text, characters: "new" }, 80), undefined);
  const other = Array.from({ length: 129 }, (_, id) => ({ ...text(id, "Arial", { characters: "ab" }), width: 50 }));
  assert.deepEqual([...textBatches([page(original, ...other)])].map((batch) => batch.length), [128, 1]);
});
