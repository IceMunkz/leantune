// Checked state of the manual-steps checklist, kept in localStorage.

const KEY = "leantune.manual-done.v1";

function load(): string[] {
  try {
    const raw = localStorage.getItem(KEY);
    const v = raw ? JSON.parse(raw) : [];
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

export const manualDone = $state({ ids: load() });

function save() {
  try {
    localStorage.setItem(KEY, JSON.stringify(manualDone.ids));
  } catch {
    // Storage unavailable; the checklist just won't persist.
  }
}

export function isDone(id: string): boolean {
  return manualDone.ids.includes(id);
}

export function setDone(id: string, done: boolean) {
  const has = manualDone.ids.includes(id);
  if (done && !has) manualDone.ids = [...manualDone.ids, id];
  else if (!done && has) manualDone.ids = manualDone.ids.filter((x) => x !== id);
  save();
}

export function resetManual() {
  manualDone.ids = [];
  save();
}

export function manualDoneCount(ids: string[]): number {
  return ids.filter((id) => manualDone.ids.includes(id)).length;
}
