import assert from "node:assert/strict";
import test from "node:test";
import {
  formatBytes,
  isCherryIntegrated,
  parseWorktrees,
  planWorktreeAction,
} from "../scripts/clean-worktrees.mjs";

test("parseWorktrees extracts paths, branches, and detached states from git porcelain output", () => {
  const sample = [
    "worktree /repo",
    "HEAD 1111111",
    "branch refs/heads/main",
    "",
    "worktree /wt/feature",
    "HEAD 2222222",
    "branch refs/heads/t3/feature",
    "",
    "worktree /wt/detached",
    "HEAD 3333333",
    "detached",
  ].join("\n");

  assert.deepEqual(parseWorktrees(sample), [
    { path: "/repo", head: "1111111", branch: "main", detached: false, bare: false },
    { path: "/wt/feature", head: "2222222", branch: "t3/feature", detached: false, bare: false },
    { path: "/wt/detached", head: "3333333", branch: null, detached: true, bare: false },
  ]);
});

test("isCherryIntegrated accepts empty or patch-matched commits and rejects unintegrated commits", () => {
  assert.equal(isCherryIntegrated(""), true);
  assert.equal(isCherryIntegrated("- abc123\n- def456\n"), true);
  assert.equal(isCherryIntegrated("- abc123\n+ def456\n"), false);
});

test("planWorktreeAction protects primary, dirty, and active worktrees", () => {
  const gib = 1024 ** 3;
  assert.equal(
    planWorktreeAction(
      { isPrimary: true, isCurrent: false, integrated: true, dirtyCount: 0, targetBytes: gib },
      { allTargets: true, removeMerged: true, includeCurrent: true },
    ),
    "keep",
  );
  assert.equal(
    planWorktreeAction(
      { isPrimary: false, isCurrent: false, integrated: true, dirtyCount: 2, targetBytes: gib },
      { removeMerged: true },
    ),
    "keep",
  );
  assert.equal(
    planWorktreeAction(
      { isPrimary: false, isCurrent: false, integrated: false, dirtyCount: 0, targetBytes: gib },
      { removeMerged: true },
    ),
    "keep",
  );
  assert.equal(
    planWorktreeAction(
      { isPrimary: false, isCurrent: false, integrated: true, dirtyCount: 0, targetBytes: gib },
      { removeMerged: true },
    ),
    "remove-worktree",
  );
  assert.equal(
    planWorktreeAction(
      { isPrimary: false, isCurrent: false, integrated: false, dirtyCount: 3, targetBytes: gib },
      { allTargets: true },
    ),
    "clean-target",
  );
  assert.equal(
    planWorktreeAction(
      { isPrimary: false, isCurrent: true, integrated: true, dirtyCount: 0, targetBytes: gib },
      { allTargets: true, includeCurrent: false },
    ),
    "keep",
  );
  assert.equal(
    planWorktreeAction(
      { isPrimary: false, isCurrent: true, integrated: true, dirtyCount: 0, targetBytes: gib },
      { allTargets: true, includeCurrent: true },
    ),
    "clean-target",
  );
});

test("formatBytes formats zero and binary units cleanly", () => {
  assert.equal(formatBytes(0), "0 B");
  assert.equal(formatBytes(512), "512 B");
  assert.equal(formatBytes(1024 ** 3), "1.00 GiB");
});
