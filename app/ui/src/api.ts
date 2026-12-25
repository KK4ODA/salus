// The one door to the core. In the app this is a Tauri command, in tests a
// request to the same core running behind a local test server.

declare global {
  interface Window {
    __TAURI__?: {
      core: { invoke<T>(name: string, args?: object): Promise<T> };
      event: { listen(name: string, heard: () => void): Promise<unknown> };
    };
  }
}

/** A code from the core. `words.ts` has the sentence for it. */
export class Fault extends Error {
  constructor(readonly code: string) {
    super(code);
  }
}

export async function call<T = null>(name: string, args: object | null = null): Promise<T> {
  const tauri = window.__TAURI__;
  if (tauri) {
    try {
      return await tauri.core.invoke<T>("call", { name, args });
    } catch (code) {
      throw new Fault(typeof code === "string" ? code : "failed");
    }
  }
  const response = await fetch(`/call/${name}`, { method: "POST", body: JSON.stringify(args) });
  const answer = (await response.json()) as { ok: T } | { fault: string };
  if ("fault" in answer) throw new Fault(answer.fault);
  return answer.ok;
}

export const quit = () => window.__TAURI__?.core.invoke("quit");

export function onLocked(heard: () => void) {
  void window.__TAURI__?.event.listen("locked", heard);
}

export type Stage = "disclaimer" | "setup" | "locked" | "open";
export interface State {
  stage: Stage;
  disclaimer: string;
  accepted_at: string | null;
  version: string;
  contained: boolean;
  synthetic: boolean;
}

export interface Line {
  id: number;
  title: string;
  kind: string;
  date: string;
  person_id: number | null;
  person: string | null;
  visit_id: number | null;
  filed: boolean;
  reading: string;
  media: string;
  same_text_as: number | null;
  added_at: string;
}

export type Field = "title" | "kind" | "date" | "person" | "visit" | "note";
export interface Statement {
  field: Field;
  value: string;
  origin: "read" | "you";
  page: number | null;
  quote: string | null;
  at: string;
}
export interface Whole extends Line {
  original_name: string;
  size: number;
  pages: number;
  note: string;
  source: string;
  sha256: string;
  in_vault: boolean;
  twin_title: string | null;
  statements: Statement[];
  text: string[];
}

export interface Details {
  name: string;
  specialty: string;
  organization: string;
  address: string;
  phone: string;
  fax: string;
  email: string;
  website: string;
  portal: string;
  note: string;
  is_pcp: boolean;
}
export interface Person extends Details {
  id: number;
  source: string;
  changed_at: string;
  documents: number;
  visits: number;
  last_visit: string | null;
}
export interface Candidate extends Details {
  line: number;
  unsure: boolean;
  existing: number | null;
}

export interface Visit {
  id: number;
  date: string;
  person_id: number | null;
  person: string | null;
  specialty: string | null;
  reason: string;
  note: string;
  documents: number;
}

export interface Found {
  documents: {
    document: number;
    page: number | null;
    title: string;
    date: string;
    person: string | null;
    excerpt: string;
    more: number;
  }[];
  people: { id: number; title: string; detail: string }[];
  visits: { id: number; title: string; detail: string }[];
}

export type Place = "import" | "backup" | "drive" | "vault" | "vault_program";
export interface Backup {
  at: string;
  size: number;
  documents: number;
}
export interface Archive {
  places: { place: Place; shown: string; present: boolean }[];
  backup: Backup | null;
  drive: Backup | null;
  vault: { password_set: boolean; filled_at: string | null; copied: number; waiting: number };
  recovery_checked_at: string | null;
  documents: number;
  size: number;
}

export interface Dashboard {
  documents: number;
  inbox: number;
  unreadable: number;
  people: number;
  has_pcp: boolean;
  recovery_checked: boolean;
  backup: { chosen: boolean; last: Backup | null; late: boolean };
  drive: { chosen: boolean; last: Backup | null; late: boolean };
  vault: { chosen: boolean; filled_at: string | null; waiting: number };
  recent: Line[];
  years: { year: string; count: number }[];
  visits: Visit[];
}

export interface Settings {
  idle_minutes: number;
  hide_window: boolean;
  theme: "system" | "light" | "dark";
}
export interface Privacy {
  encrypted: boolean;
  contained: boolean;
  synthetic: boolean;
  accepted_at: string | null;
  settings: Settings;
  events: { at: string; code: string }[];
}

export interface PickedFile {
  token: number;
  name: string;
  size: number;
  changed: number;
}
export type Imported = { result: "new" | "same"; document: number };
