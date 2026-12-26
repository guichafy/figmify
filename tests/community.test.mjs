import assert from "node:assert/strict";
import test from "node:test";
import { communityLink } from "../src/lib/community.ts";

test("only the page of a Community file is a link, without what tracks the visit", () => {
  const page = "https://www.figma.com/community/file/1449766519562113977/material-dashboard-shadcn";
  assert.equal(communityLink(` ${page}?searchSessionId=abc#x `), page);
  assert.equal(communityLink("figma.com/community/file/12/"), "https://www.figma.com/community/file/12");
  assert.equal(communityLink("http://www.figma.com/community/file/12"), "https://www.figma.com/community/file/12");
  for (const other of [
    "", "Material Dashboard", "https://www.figma.com/design/abc/Arquivo", "https://www.figma.com/community/plugin/12",
    "https://www.figma.com.example.dev/community/file/12", "https://example.dev/?u=figma.com/community/file/12",
    "javascript:alert(1)//figma.com/community/file/12", "https://www.figma.com/community/file/12/a b",
    "https://user@www.figma.com/community/file/12",
  ]) assert.equal(communityLink(other), null, other);
});
