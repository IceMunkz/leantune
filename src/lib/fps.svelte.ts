// FPS check state that outlives the page: a measurement keeps running (and
// its result lands in the list) when you open another page and come back.

import { api } from "./api";
import { toast } from "./state.svelte";
import type { FpsRun } from "./types";

export const fps = $state({
  /** When the current measurement started (ms) and its plan, for the countdown. */
  measuring: null as { started: number; delay: number; seconds: number; name: string } | null,
  /** A measurement is running that this window didn't start (e.g. before it was reopened). */
  elsewhere: false,
  runs: [] as FpsRun[],
  /** Runs ticked to compare (at most two). */
  picked: [] as string[],
  /** The run just measured, highlighted. */
  latest: null as string | null,
  loaded: false,
});

export async function loadRuns() {
  try {
    fps.runs = await api.fpsRuns();
    // Ticked runs that are gone (deleted, or past the 50-run limit) are dropped.
    fps.picked = fps.picked.filter((id) => fps.runs.some((r) => r.id === id));
    fps.loaded = true;
  } catch {
    /* keep what we have */
  }
  if (!fps.measuring) {
    fps.elsewhere = await api.fpsBusy().catch(() => false);
  }
}

export async function measure(pid: number, name: string, seconds: number, delay: number, label: string): Promise<boolean> {
  if (fps.measuring) return false;
  fps.measuring = { started: Date.now(), delay, seconds, name };
  try {
    const run = await api.fpsMeasure(pid, name, seconds, delay, label);
    // The backend's list is the truth (it keeps the newest 50).
    await loadRuns();
    fps.latest = run.id;
    const prev = fps.runs.find((r) => r.id !== run.id && r.process.toLowerCase() === run.process.toLowerCase());
    fps.picked = prev ? [prev.id, run.id] : [run.id];
    const s = run.stats;
    toast("success", `${run.process}: ${s.avg_fps.toFixed(0)} FPS average, ${s.low1_fps.toFixed(0)} 1% low`, run.ended === "exited" ? ["The game closed early; the result covers the time it ran."] : []);
    return true;
  } catch (e) {
    const msg = (e as Error).message;
    if (msg !== "Cancelled") toast("error", "Couldn't measure", [msg]);
    return false;
  } finally {
    fps.measuring = null;
  }
}

export async function cancel() {
  await api.fpsCancel().catch(() => {});
  fps.elsewhere = false;
}
