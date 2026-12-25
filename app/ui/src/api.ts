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
  /** Visits to this person need no update. */
  no_updates: boolean;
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
  time: string;
  /** What the person said about it. Empty until they do. */
  state: "" | "happened" | "cancelled";
  tell: "" | "yes" | "no";
  discussed: string;
  changes: string;
  plan: string;
  for_pcp: string;
}

export interface Paper {
  id: number;
  title: string;
  date: string;
}
export interface Test {
  id: number;
  what: string;
  source_id: number | null;
  page: number | null;
  dropped: boolean;
  result: Paper | null;
  /** Could be the result. The person decides. */
  maybe: Paper | null;
}
export type UpdateStage =
  | "cancelled" | "draft" | "approved" | "handed" | "news" | "reply" | "results" | "done"
  | "excluded" | "unclear" | "upcoming" | "earlier" | "confirm" | "ready" | "documents";
export interface VisitRow extends Visit {
  stage: UpdateStage;
  message_id: number | null;
  sent_on: string | null;
  summary: boolean;
  tests: Test[];
}
export interface Recipient {
  id: number;
  name: string;
  practice: string;
  portal: string;
}
export interface Updates {
  visits: VisitRow[];
  /** Filed summaries of visits that are not in the archive. */
  loose: (Paper & { person: string })[];
  history: {
    id: number;
    state: UpdateState;
    subject: string;
    recipient: string;
    recipient_id: number | null;
    sent_on: string | null;
    reply_on: string | null;
    visits: number[];
  }[];
  recipient: Recipient | null;
}
export type UpdateState = "draft" | "approved" | "handed" | "sent";
export type Style = "brief" | "standard" | "detailed" | "results" | "own";
export interface Update {
  id: number;
  state: UpdateState;
  style: Style;
  recipient: Recipient;
  recipient_print: string;
  recipient_confirmed: boolean;
  subject: string;
  body: string;
  edited: boolean;
  stale: boolean;
  sent_on: string | null;
  reply_wanted: boolean;
  reply_on: string | null;
  reply_id: number | null;
  reply_note: string;
  visits: Visit[];
  lines: {
    position: number;
    visit_id: number;
    part: string;
    text: string;
    origin: "document" | "you" | "salus";
    document_id: number | null;
    page: number | null;
    used: boolean;
    fits: boolean;
    title: string | null;
  }[];
  files: { position: number; document_id: number | null; title: string; media: string | null; size: number | null; attached: boolean }[];
  copies: string[];
  said: { document_id: number; title: string; page: number; text: string }[];
  events: [string, string][];
}

export interface CalendarEntry {
  calendar_id: string;
  date: string;
  time: string;
  /** Set instead of the date when the calendar gives world time. */
  utc: string | null;
  title: string;
  place: string;
  cancelled: boolean;
  repeats: boolean;
  person_id: number | null;
  visit_id: number | null;
  visit_date: string | null;
  visit_time: string | null;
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

export type Place = "import" | "backup" | "drive" | "vault" | "vault_program" | "attach";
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
  garmin: Connection;
  recent: Line[];
  years: { year: string; count: number }[];
  visits: Visit[];
}

export interface Settings {
  idle_minutes: number;
  hide_window: boolean;
  theme: "system" | "light" | "dark";
  update_style: Exclude<Style, "results">;
  update_wait_days: number;
  update_from: string;
  update_limit: number;
  clipboard_seconds: number;
  your_name: string;
  update_template: string;
  garmin_hours: number;
  garmin_recheck_days: number;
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

export type Kind = "daily" | "sleep" | "hrv" | "weight" | "vo2max" | "exercise";
export interface Connection {
  connected_at: string | null;
  key_ends: string | null;
  /** Days until the key ends. */
  key_days: number | null;
  key_soon: boolean;
  /** 0 when only the person starts it. */
  hours: number;
  recheck_days: number;
  from: string | null;
  ok_at: string | null;
  try_at: string | null;
  trouble: string | null;
  refused: Kind[];
}
export interface Garmin {
  connection: Connection;
  coverage: {
    metric: string;
    first: string;
    last: string;
    days: number;
    span: number;
    from_api: number;
    gap: { from: string; to: string; days: number } | null;
  }[];
  sessions: number;
  changed: number;
  files: number;
  imported_at: string | null;
}
export interface Kept {
  added: number;
  changed: number;
  odd: number;
}
export interface PickedExport {
  file: PickedFile;
  inside: { files: number; others: number };
}
/** One file of the export. Null after the last one. */
export type ExportStep = { Read: Kept } | "Known" | "Unreadable" | null;
export interface SyncStep {
  began: string;
  left: number;
  kept: Kept;
  stopped: string | null;
}

/** Day, value, whether it came through the connection, and what Garmin said before. */
export type Value = [string, number, boolean, number | null];
export interface Mean {
  value: number | null;
  days: number;
}
export interface Metric {
  metric: string;
  values: Value[];
  averages: [string, number][];
  latest: { day: string; value: number };
  week: Mean;
  usual: { low: number; middle: number; high: number; days: number } | null;
}
export interface Session {
  day: string;
  time: string;
  what: string;
  seconds: number | null;
  metres: number | null;
  heart_avg: number | null;
  heart_max: number | null;
}
export interface Happening {
  source: "visit" | "document" | "mark";
  id: number;
  day: string;
  text: string;
}
export interface Trends {
  metrics: Metric[];
  sessions: Session[];
  events: Happening[];
}
export interface Comparison {
  first: string;
  last: string;
  after_days: number;
  metrics: { metric: string; enough: boolean; before: Mean; after: Mean }[];
  events: Happening[];
}
