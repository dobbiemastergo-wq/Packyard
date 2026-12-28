import { invoke } from "@tauri-apps/api/core";

/** Keeps an error for the help file. */
export function noteError(error: unknown) {
  const text = error instanceof Error ? (error.stack ?? String(error)) : String(error);
  // There is nobody to tell when this doesn't work either.
  invoke("note_error", { text }).catch(() => {});
}
