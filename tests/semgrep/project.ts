// @ts-nocheck: fixtures are read by Semgrep, not compiled.
// Test cases for .semgrep/project.yml. Run with `pnpm test:semgrep`.

// ruleid: tauri-ipc-outside-lib
import { invoke } from "@tauri-apps/api/core";
// ruleid: tauri-ipc-outside-lib
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
// ruleid: tauri-ipc-outside-lib
import * as core from "@tauri-apps/api/core";

// ok: tauri-ipc-outside-lib
import { api } from "../lib/tauri";
// ok: tauri-ipc-outside-lib
import { getVersion } from "@tauri-apps/api/app";

export async function lazy() {
  // ruleid: tauri-ipc-outside-lib
  return import("@tauri-apps/api/core");
}
