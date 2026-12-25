import { useState, type ReactNode } from "react";
import { call, type Archive, type Garmin, type Privacy as Facts, type Settings, type State } from "../api";
import { Dialog, Form, Heading, Input, Tag, useAction, useData, useShell } from "../parts";
import { DisclaimerText, NewPassword, RecoveryKey, samePassword } from "../Start";
import { events, moment } from "../words";

const Row = ({ title, detail, children }: { title: string; detail: ReactNode; children?: ReactNode }) => (
  <div className="row">
    <div>
      <b>{title}</b>
      <small>{detail}</small>
    </div>
    {children}
  </div>
);

export function Privacy({ state }: { state: State }) {
  const { changed, fail } = useShell();
  const p = useData<Facts>("privacy");
  const archive = useData<Archive>("archive");
  const garmin = useData<Garmin>("garmin");
  const [dialog, setDialog] = useState<"password" | "new" | "check" | "report" | "disclaimer">();
  if (!p) return null;
  const set = (name: keyof Settings, value: string) => call("change_setting", { name, value }).then(changed, fail);
  const close = () => setDialog(undefined);
  return (
    <div className="page">
      <Heading title="Privacy and security" detail="What protects your records on this PC, and what does not" />
      <section className="block">
        <h2>Protection now</h2>
        <Row
          title="Encrypted on this PC"
          detail="Documents, details, text and settings are in one database that only your password or recovery key opens."
        >
          {p.encrypted ? <Tag is="good">Confirmed</Tag> : <Tag is="bad">Not encrypted</Tag>}
        </Row>
        <Row
          title="Cut off from the internet"
          detail={
            p.contained
              ? "Windows keeps this window, with all your records, in a container without network access."
              : "Windows does not confirm the container that keeps this window offline."
          }
        >
          {p.contained ? <Tag is="good">Confirmed</Tag> : <Tag is={p.synthetic ? "look" : "bad"}>Not contained</Tag>}
        </Row>
        <Row
          title="One part can go online"
          detail="A small separate program fetches measurements from Garmin. It gets your key and the days to ask for, and nothing from your records. Without a key it never runs."
        >
          {garmin?.connection.connected_at ? <Tag is="plain">In use</Tag> : <Tag is="plain">Not used</Tag>}
        </Row>
        <Row title="No AI service, no usage statistics" detail="Salus reads documents with fixed rules on this PC and reports to no one.">
          <Tag is="good">Built in</Tag>
        </Row>
      </section>

      <section className="block">
        <h2>Limits you should know</h2>
        <p>
          While Salus is unlocked, a harmful program under your Windows account, or someone at your keyboard, can see what
          you see. Copies that you save or export are not encrypted. Salus cannot help if both your password and your
          recovery key are lost.
        </p>
      </section>

      <section className="block">
        <h2>Locking</h2>
        <Row title="Lock after no use" detail="Salus also locks when Windows locks or sleeps.">
          <select
            aria-label="Lock after"
            value={p.settings.idle_minutes}
            onChange={(e) => set("idle_minutes", e.target.value)}
          >
            {[...new Set([2, 5, 10, 20, 30, 60, p.settings.idle_minutes])]
              .sort((a, b) => a - b)
              .map((m) => (
                <option key={m} value={m}>
                  {m} minutes
                </option>
              ))}
          </select>
        </Row>
        <Row title="Hide from screenshots" detail="Screen sharing, screenshots and Windows Recall see an empty window.">
          <input
            type="checkbox"
            aria-label="Hide from screenshots"
            checked={p.settings.hide_window}
            onChange={(e) => set("hide_window", e.target.checked ? "yes" : "no")}
          />
        </Row>
        <Row title="Password" detail="Older backups keep the password they were made with.">
          <button onClick={() => setDialog("password")}>Change</button>
        </Row>
        <Row
          title="Recovery key"
          detail={
            archive?.recovery_checked_at
              ? `Your paper copy was checked ${moment(archive.recovery_checked_at, false)}.`
              : "You have not yet typed it from your paper copy."
          }
        >
          <div className="actions">
            <button onClick={() => setDialog("check")}>Check my copy</button>
            <button onClick={() => setDialog("new")}>Make a new key</button>
          </div>
        </Row>
      </section>

      <section className="block">
        <h2>Appearance</h2>
        <Row title="Colours" detail="Follows Windows unless you choose.">
          <div className="choice">
            {(["system", "light", "dark"] as const).map((t) => (
              <button key={t} aria-pressed={p.settings.theme === t} onClick={() => set("theme", t)}>
                {{ system: "Windows", light: "Light", dark: "Dark" }[t]}
              </button>
            ))}
          </div>
        </Row>
      </section>

      <section className="block">
        <h2>About</h2>
        <Row title={`Salus ${state.version}`} detail="Open source under the Apache 2.0 license.">
          <button onClick={() => setDialog("report")}>Problem report</button>
        </Row>
        <Row
          title="Medical and software disclaimer"
          detail={p.accepted_at ? `You accepted it ${moment(p.accepted_at)}.` : ""}
        >
          <button onClick={() => setDialog("disclaimer")}>Read</button>
        </Row>
      </section>

      <section className="block">
        <h2>What happened to the archive</h2>
        <p className="quiet">Salus notes these events without any detail from your records.</p>
        <table>
          <thead>
            <tr>
              <th>When</th>
              <th>Event</th>
            </tr>
          </thead>
          <tbody>
            {p.events.slice(0, 12).map((e, i) => (
              <tr key={i}>
                <td>{moment(e.at)}</td>
                <td>{events[e.code] ?? e.code}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>

      {dialog === "password" && <ChangePassword onClose={close} />}
      {dialog === "new" && <NewKey onClose={close} />}
      {dialog === "check" && (
        <Dialog title="Check your recovery key" onClose={close}>
          <CheckKey onClose={close} />
        </Dialog>
      )}
      {dialog === "report" && <Report onClose={close} />}
      {dialog === "disclaimer" && (
        <Dialog title="Disclaimer" onClose={close} wide>
          <div className="paper-text">
            <DisclaimerText text={state.disclaimer} />
          </div>
          <div className="actions end">
            <button onClick={close}>Close</button>
          </div>
        </Dialog>
      )}
    </div>
  );
}

function ChangePassword({ onClose }: { onClose(): void }) {
  const { tell, changed } = useShell();
  const [current, setCurrent] = useState("");
  const [fresh, setFresh] = useState<[string, string]>(["", ""]);
  return (
    <Dialog title="Change password" onClose={onClose}>
      <Form
        act="Change password"
        disabled={!current || !samePassword(fresh)}
        onCancel={onClose}
        onSend={async () => {
          await call("change_password", { current, password: fresh[0] });
          tell("Password changed.");
          changed();
          onClose();
        }}
      >
        <Input label="Present password" type="password" value={current} onChange={setCurrent} autoFocus />
        <NewPassword value={fresh} onChange={setFresh} />
      </Form>
    </Dialog>
  );
}

function CheckKey({ onClose }: { onClose(): void }) {
  const { tell, changed } = useShell();
  const [typed, setTyped] = useState("");
  return (
    <Form
      act="Check"
      disabled={!typed}
      onCancel={onClose}
      onSend={async () => {
        await call("check_recovery_key", { recovery_key: typed });
        tell("The key on your paper is right.");
        changed();
        onClose();
      }}
    >
      <Input
        label="Type the key from your paper"
        value={typed}
        onChange={setTyped}
        hint="Capitals, spaces and dashes do not matter."
        autoFocus
      />
    </Form>
  );
}

function NewKey({ onClose }: { onClose(): void }) {
  const { changed } = useShell();
  const [password, setPassword] = useState("");
  const [key, setKey] = useState("");
  return (
    <Dialog title="Make a new recovery key" onClose={onClose}>
      {!key ? (
        <>
          <p>The key you have now stops working for this archive. It still opens backups made before today.</p>
          <Form
            act="Make a new key"
            disabled={!password}
            onCancel={onClose}
            onSend={async () => {
              setKey((await call<{ recovery_key: string }>("new_recovery_key", { password })).recovery_key);
              setPassword("");
              changed();
            }}
          >
            <Input label="Password" type="password" value={password} onChange={setPassword} autoFocus />
          </Form>
        </>
      ) : (
        <>
          <p>Write it on paper, twice, and keep the copies in different places. Salus shows it only now.</p>
          <RecoveryKey value={key} />
          <CheckKey onClose={onClose} />
        </>
      )}
    </Dialog>
  );
}

function Report({ onClose }: { onClose(): void }) {
  const { tell } = useShell();
  const [busy, run] = useAction();
  const text = useData<string>("report");
  return (
    <Dialog title="Problem report" onClose={onClose}>
      <p>This is the whole report: versions, counts and events. It has no names, dates of care or text from your records.</p>
      <pre tabIndex={0}>{text}</pre>
      <div className="actions end">
        <button onClick={onClose}>Close</button>
        <button
          className="main"
          disabled={busy}
          onClick={() => run(async () => (await call("save_report"), tell("Report saved.")))}
        >
          Save
        </button>
      </div>
    </Dialog>
  );
}
