import type { ReactNode } from "react";
import type { Dashboard as Overview, Updates } from "../api";
import { Heading, Tag, useData, useShell } from "../parts";
import { keyEnds, needsKey } from "./Garmin";
import { DocumentRow } from "./Visits";
import { day, explainCode, many, moment, today } from "../words";

const Row = ({ title, detail, tag, children }: { title: string; detail: ReactNode; tag?: ReactNode; children?: ReactNode }) => (
  <div className="row">
    <div>
      <b>{title}</b>
      <small>{detail}</small>
    </div>
    {tag}
    {children && <div className="actions">{children}</div>}
  </div>
);

/** A short trouble with the network needs nobody. */
const recent = (at: string | null) => at !== null && Date.now() - Date.parse(at) < 3 * 86_400_000;

export function Dashboard() {
  const { go, importFiles, importing } = useShell();
  const d = useData<Overview>("dashboard");
  const updates = useData<Updates>("updates", { today: today() });
  if (!d) return null;
  const at = (...stages: string[]) => (d.has_pcp && updates?.visits.filter((v) => stages.includes(v.stage))) || [];
  const [copied, due, unsure] = [at("handed"), at("ready", "news", "draft", "approved"), at("confirm")];
  const setUp = !d.documents || !d.people || !d.has_pcp || !d.backup.chosen || !d.recovery_checked;
  const most = Math.max(1, ...d.years.map((y) => y.count));
  const backups = () => go({ page: "archive" });
  const lateBackup = d.backup.chosen && d.backup.late;
  const lateDrive = d.drive.chosen && d.drive.late;
  const g = d.garmin;
  const garmin = needsKey(g) || g.key_soon || (!!g.trouble && !recent(g.ok_at));
  const calm = !garmin && !d.inbox && !lateBackup && !lateDrive && !setUp && !copied.length && !due.length && !unsure.length;
  return (
    <div className="page">
      <Heading
        title="Dashboard"
        detail={
          d.documents
            ? `${many(d.documents, "document")}, ${many(d.people, "person", "people")} on your care team`
            : "Your records stay on this PC."
        }
      />
      <div className={d.documents ? "columns" : undefined}>
        <div>
          <section className="block">
            <h2>{setUp && !d.documents ? "First steps" : "Needs your attention"}</h2>
            {d.inbox > 0 && (
              <Row title={`${many(d.inbox, "document")} in the inbox`} detail="Look over what Salus read, then file them.">
                <button className="main" onClick={() => go({ page: "inbox" })}>
                  Open inbox
                </button>
              </Row>
            )}
            {copied.map((v) => (
              <Row
                key={v.id}
                title={`Did you send the update about the visit to ${v.person ?? "a specialist"}?`}
                detail="You copied it for the portal. Salus cannot see what happened there."
              >
                <button onClick={() => go({ page: "updates", id: v.message_id! })}>Answer</button>
              </Row>
            ))}
            {due.length > 0 && (
              <Row
                title={`${many(due.length, "visit")} to tell ${updates!.recipient!.name} about`}
                detail={due.map((v) => v.specialty || v.person).join(", ")}
              >
                <button onClick={() => go({ page: "updates" })}>Care coordination</button>
              </Row>
            )}
            {unsure.length > 0 && (
              <Row title={`Did ${unsure.length === 1 ? "this visit" : `these ${unsure.length} visits`} happen?`} detail={unsure.map((v) => [v.person, day(v.date)].join(", ")).join("; ")}>
                <button onClick={() => go({ page: "updates" })}>Answer</button>
              </Row>
            )}
            {!d.documents && (
              <Row title="Import your documents" detail="PDF files, photos, letters and results. Your own copies stay where they are.">
                <button className="main" onClick={importFiles} disabled={!!importing}>
                  Import files
                </button>
              </Row>
            )}
            {!d.people ? (
              <Row title="Add your care team" detail="From one Obsidian note that you choose, or by hand.">
                <button onClick={() => go({ page: "people" })}>Care team</button>
              </Row>
            ) : (
              !d.has_pcp && (
                <Row title="Say who your primary care physician is" detail="Open their entry and choose “Set as primary care”.">
                  <button onClick={() => go({ page: "people" })}>Care team</button>
                </Row>
              )
            )}
            {!d.backup.chosen && (
              <Row title="Choose a folder for daily backups" detail="Without a backup, a broken disk takes everything with it.">
                <button onClick={backups}>Set up</button>
              </Row>
            )}
            {!d.recovery_checked && (
              <Row title="Check your recovery key" detail="You have not yet typed it from your paper copy.">
                <button onClick={() => go({ page: "privacy" })}>Check</button>
              </Row>
            )}
            {lateBackup && (
              <Row
                title={d.backup.last ? "The last backup is old" : "No backup yet"}
                detail={d.backup.last ? `Made ${moment(d.backup.last.at)}` : "Salus tries again every few minutes."}
                tag={<Tag is="bad">Late</Tag>}
              >
                <button onClick={backups}>Backups</button>
              </Row>
            )}
            {lateDrive && (
              <Row
                title="Update the external drive"
                detail={d.drive.last ? `Last backup there ${moment(d.drive.last.at)}` : "Nothing is on it yet."}
                tag={<Tag is="look">Due</Tag>}
              >
                <button onClick={backups}>Backups</button>
              </Row>
            )}
            {garmin && (
              <Row
                title={needsKey(g) ? "Garmin needs a new key" : g.key_soon ? "The Garmin key ends soon" : "Nothing new from Garmin"}
                detail={g.trouble ? explainCode(g.trouble) : keyEnds(g)}
                tag={<Tag is="look">{needsKey(g) || g.key_soon ? "New key" : "Late"}</Tag>}
              >
                <button onClick={() => go({ page: "garmin" })}>Garmin</button>
              </Row>
            )}
            {calm && <Row title="Nothing right now" detail={`Last backup ${moment(d.backup.last!.at)}`} tag={<Tag is="good">Up to date</Tag>} />}
          </section>
          {d.recent.length > 0 && (
            <section className="block">
              <h2>Recently added</h2>
              {d.recent.map((line) => (
                <DocumentRow key={line.id} line={line} />
              ))}
            </section>
          )}
        </div>
        {d.documents > 0 && (
          <div>
            <section className="block">
              <h2>Visits</h2>
              {d.visits.map((v) => (
                <button className="row" key={v.id} onClick={() => go({ page: "visits", id: v.id })}>
                  <span className="when">{day(v.date)}</span>
                  <div>
                    <b>{v.person ?? (v.reason || "Visit")}</b>
                    <small>{v.specialty || v.reason}</small>
                  </div>
                </button>
              ))}
              {!d.visits.length && (
                <p className="quiet">
                  None yet. <button className="link" onClick={() => go({ page: "visits" })}>Add a visit</button>
                </p>
              )}
            </section>
            <section className="block">
              <h2>Documents by year</h2>
              <div className="years">
                {[...d.years].reverse().map((y) => (
                  <button
                    key={y.year}
                    onClick={() => go({ page: "library", year: y.year || "-" })}
                    aria-label={`${y.year || "No date"}: ${many(y.count, "document")}`}
                  >
                    <span>{y.year || "No date"}</span>
                    <i style={{ width: `${(100 * y.count) / most}%` }} />
                    <span>{y.count}</span>
                  </button>
                ))}
              </div>
            </section>
          </div>
        )}
      </div>
    </div>
  );
}
