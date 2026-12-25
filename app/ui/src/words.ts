import { Fault, type Style, type UpdateStage } from "./api";

const faults: Record<string, string> = {
  locked: "Salus is locked.",
  wrong_password: "That password is not right.",
  wrong_recovery_key: "This is a valid recovery key, but not for this archive.",
  mistyped_recovery_key: "That recovery key has a typing mistake. Compare each group with your paper copy.",
  short_password: "Use at least 12 characters.",
  already_set_up: "There is already an archive on this PC.",
  not_found: "That is no longer here.",
  invalid: "That is not something Salus can use here.",
  newer: "A newer version of Salus wrote this. Update Salus first.",
  zipped: "This is a ZIP file. Extract it, then import the files inside.",
  empty: "This is empty.",
  no_pcp: "Set your primary care physician in the care team first.",
  recipient_first: "Look at the recipient first, and confirm that it is right.",
  unfinished: "This visit is part of an update that is not finished. Finish or discard it first.",
  wrong_step: "That is not possible at this step.",
  stale: "The records, files or recipient have changed since then. Go back to the draft and look again.",
  no_address: "The care team entry has no web address for the portal. Add one that starts with https://.",
  template: "Salus cannot fill this template. Keep {each visit} and {end}, and use only the names listed.",
  database: "The archive did not accept that. Try again.",
  database_damaged: "The archive on this PC is damaged. Restore your last backup.",
  backup_damaged: "This file is not a complete Salus backup.",
  missing: "The file, folder or drive is not there. Check that it is connected.",
  not_chosen: "Choose the folder first.",
  denied: "Windows did not allow this. Check that you may write to that folder.",
  disk_full: "The disk is full.",
  too_large: "This file is larger than 250 MB, the most that Salus keeps.",
  damaged: "This document is damaged.",
  protected: "This document needs a password.",
  gave_up: "This document took too long to read.",
  not_a_vault: "There is no Cryptomator vault in this folder. Choose the folder that contains vault.cryptomator.",
  not_the_program: "Choose the file cryptomator-cli.exe.",
  vault_password: "Cryptomator did not accept the vault password.",
  vault_program: "Cryptomator could not open the vault. Check that WinFsp is installed.",
  vault_busy: "Salus is still working on another copy. Try again in a moment.",
  not_an_export: "Salus finds no Garmin measurements in this file. Choose the ZIP file from Garmin, not a file from inside it.",
  no_key: "Windows keeps no Garmin key for Salus. Connect again with a key.",
  key_rejected: "Garmin did not accept the key. It has ended, was deleted, or is not complete.",
  offline: "Garmin could not be reached.",
  paused: "Garmin asked Salus to wait. Salus tries again later.",
  odd_answer: "Garmin answered in a way that Salus does not understand. What you have is unchanged.",
  garmin_busy: "Salus is still fetching from Garmin.",
  lost: "Salus lost a part of itself. Close it and open it again.",
  failed: "That did not work. Try again.",
};

/** The sentence for a code. */
export const explainCode = (code: string) => faults[code] ?? faults.failed!;

/** The sentence for an error. Empty when the person cancelled a dialog. */
export function explain(error: unknown): string {
  const code = error instanceof Fault ? error.code : "failed";
  return code === "cancelled" ? "" : (faults[code] ?? faults.failed!);
}

export const kinds: [string, string][] = [
  ["visit_summary", "Visit summary"],
  ["note", "Clinic note or letter"],
  ["lab", "Laboratory result"],
  ["imaging", "Imaging report"],
  ["pathology", "Pathology report"],
  ["procedure", "Procedure report"],
  ["discharge", "Hospital discharge"],
  ["medication", "Medication list or prescription"],
  ["immunization", "Immunization record"],
  ["referral", "Referral"],
  ["message", "Message"],
  ["billing", "Bill or insurance"],
  ["other", "Other"],
];
export const kindName = (code: string) => kinds.find(([k]) => k === code)?.[1] ?? "";

export const readings: Record<string, string> = {
  no_text: "No text found. It looks like a scan or photo, so search covers only the details you enter.",
  not_supported: "Salus keeps this file but cannot show it. Save a copy to open it in another program.",
  damaged: "This file seems damaged. Salus keeps it as it is.",
  protected: "This file needs a password. Salus keeps it but cannot read it.",
  gave_up: "This file was too much for the document reader. Salus keeps it as it is.",
};

export const events: Record<string, string> = {
  created: "Archive created",
  unlocked: "Unlocked",
  recovered: "Unlocked with the recovery key, new password set",
  locked: "Locked",
  locked_idle: "Locked after no use",
  locked_windows: "Locked with Windows",
  closed: "Closed",
  replaced: "Set aside before a restore",
  restored: "Restored from a backup",
  password_changed: "Password changed",
  recovery_key_replaced: "Recovery key replaced",
  recovery_key_checked: "Recovery key checked",
  backup_checked: "Backup made and tested",
  backup_failed: "Backup failed",
  vault_filled: "Vault copy updated",
  vault_failed: "Vault copy failed",
  portal_opened: "Patient portal opened in your browser",
  attachments_saved: "Files to attach saved outside Salus, not encrypted",
  garmin_connected: "Garmin key added",
  garmin_disconnected: "Garmin key removed",
  garmin_synced: "Garmin measurements fetched",
  garmin_failed: "Garmin fetch stopped early",
  garmin_imported: "Garmin export read",
  garmin_removed: "All Garmin measurements removed",
  exported: "Everything exported, not encrypted",
  original_saved: "A document saved outside Salus, not encrypted",
};

const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
export const monthName = (n: number) => months[n]!;
/** `2026-11-19` as 19 Nov 2026. A date has no time zone, so none is applied. */
export function day(iso: string | null | undefined): string {
  const [y, m, d] = (iso ?? "").split("-").map(Number);
  return y && m && d ? `${d} ${months[m - 1]} ${y}` : "No date";
}

/** Today where this PC is, as `2026-11-19`. */
export function today(back = 0): string {
  const t = new Date();
  t.setDate(t.getDate() - back);
  return localDay(t);
}
export function localDay(t: Date): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${t.getFullYear()}-${two(t.getMonth() + 1)}-${two(t.getDate())}`;
}

/** A moment, in the time zone of this PC. */
export function moment(utc: string, withTime = true): string {
  const t = new Date(utc);
  const two = (n: number) => String(n).padStart(2, "0");
  const date = `${t.getDate()} ${months[t.getMonth()]} ${t.getFullYear()}`;
  return withTime ? `${date}, ${two(t.getHours())}:${two(t.getMinutes())}` : date;
}

export function size(bytes: number): string {
  if (bytes < 1000) return `${bytes} bytes`;
  const units = ["KB", "MB", "GB"];
  let n = bytes / 1000;
  let i = 0;
  while (n >= 1000 && i < 2) {
    n /= 1000;
    i++;
  }
  return `${n < 10 ? n.toFixed(1) : Math.round(n)} ${units[i]}`;
}

export const many = (n: number, one: string, more = `${one}s`) => `${n.toLocaleString("en-US")} ${n === 1 ? one : more}`;

export const stages: Record<UpdateStage, ["good" | "look" | "plain", string]> = {
  confirm: ["look", "Did it happen?"],
  documents: ["plain", "Waits for the summary"],
  ready: ["look", "Ready to prepare"],
  draft: ["look", "Draft"],
  approved: ["look", "Approved, not sent"],
  handed: ["look", "Copied. Did you send it?"],
  news: ["look", "New information"],
  reply: ["plain", "Waits for a reply"],
  results: ["plain", "Waits for results"],
  done: ["plain", "Nothing open"],
  upcoming: ["plain", "Not yet"],
  unclear: ["look", "No person set"],
  earlier: ["plain", "Before your start date"],
  excluded: ["plain", "No update needed"],
  cancelled: ["plain", "Did not happen"],
};

export const styles: [Style, string][] = [
  ["brief", "Brief"],
  ["standard", "Standard"],
  ["detailed", "Detailed, with sources"],
  ["results", "Results only"],
  ["own", "Your own template"],
];

export const parts: Record<string, string> = {
  reason: "Reason",
  findings: "Findings and assessment",
  changes: "Changes in treatment",
  tests: "Tests ordered",
  results: "Results",
  plan: "Follow-up plan",
  for_pcp: "For your doctor's attention",
  missing: "Said by Salus",
};

export const updateEvents: Record<string, string> = {
  drafted: "Draft made",
  approved: "Approved by you",
  edited: "Approval taken back",
  copied: "Copied for the portal",
  sent: "Marked sent by you",
  not_sent: "Marked not sent",
  replied: "Reply noted",
};
