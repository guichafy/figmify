// @ts-nocheck: fixtures are read by Semgrep, not compiled.
// Test cases for .semgrep/project.yml. Run with `pnpm test:semgrep`.

// ruleid: tauri-ipc-outside-lib
import { invoke } from "@tauri-apps/api/core";
// ruleid: tauri-ipc-outside-lib
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
// ruleid: tauri-ipc-outside-lib
import * as core from "@tauri-apps/api/core";
// ruleid: no-tauri-window-outside-lib
import { getCurrentWindow } from "@tauri-apps/api/window";
// ruleid: no-tauri-window-outside-lib
import * as win from "@tauri-apps/api/window";

// ok: tauri-ipc-outside-lib
import { api } from "../lib/tauri";
// ok: tauri-ipc-outside-lib
import { getVersion } from "@tauri-apps/api/app";

export async function lazy() {
  // ruleid: tauri-ipc-outside-lib
  return import("@tauri-apps/api/core");
}

export async function lazyWindow() {
  // ruleid: no-tauri-window-outside-lib
  return import("@tauri-apps/api/window");
}
