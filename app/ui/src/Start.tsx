import { useEffect, useRef, useState, type ReactNode } from "react";
import { call, Fault, quit } from "./api";
import { Form, Input, Mark } from "./parts";
import { explain, moment, size } from "./words";

const Page = ({ wide, children }: { wide?: boolean; children: ReactNode }) => (
  <main className={wide ? "start wide" : "start"}>
    <div className="brand">
      <Mark size={34} />
      <span>Salus</span>
    </div>
    {children}
  </main>
);

/** DISCLAIMER.md uses headings and paragraphs only. */
export const DisclaimerText = ({ text }: { text: string }) =>
  text.split(/\n{2,}/).map((block, i) => {
    const heading = block.match(/^(#+) (.*)/);
    if (!heading) return block.trim() && <p key={i}>{block.trim()}</p>;
    return heading[1]!.length === 1 ? <h2 key={i}>{heading[2]}</h2> : <h3 key={i}>{heading[2]}</h3>;
  });

export function Disclaimer({ text, onAccept }: { text: string; onAccept(): void }) {
  const [agreed, setAgreed] = useState(false);
  const [error, setError] = useState("");
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.focus(), []);
  return (
    <Page wide>
      <h1>Before you start</h1>
      <div className="paper-text" ref={box} tabIndex={0} role="region" aria-label="Medical and software disclaimer">
        <DisclaimerText text={text} />
      </div>
      <label className="tick">
        <input type="checkbox" checked={agreed} onChange={(e) => setAgreed(e.target.checked)} />I have read and accept
        this disclaimer
      </label>
      <p className="error" role="alert">
        {error}
      </p>
      <div className="actions end">
        <button onClick={quit}>Quit</button>
        <button
          className="main"
          disabled={!agreed}
          onClick={() => call("accept_disclaimer").then(onAccept, (e) => setError(explain(e)))}
        >
          Continue
        </button>
      </div>
    </Page>
  );
}

export function NewPassword({ value, onChange }: { value: [string, string]; onChange(v: [string, string]): void }) {
  const [one, two] = value;
  return (
    <>
      <Input
        label="New password"
        type="password"
        value={one}
        onChange={(v) => onChange([v, two])}
        hint="At least 12 characters. Several unrelated words work well."
        required
      />
      <Input
        label="New password again"
        type="password"
        value={two}
        onChange={(v) => onChange([one, v])}
        hint={two && one !== two ? "The two are not the same yet." : ""}
        required
      />
    </>
  );
}
export const samePassword = ([one, two]: [string, string]) => one !== "" && one === two;

export function RecoveryKey({ value }: { value: string }) {
  return (
    <div className="recovery-key" aria-label={`Recovery key ${value}`}>
      {value.split("-").map((group, i) => (
        <span key={i}>{group}</span>
      ))}
    </div>
  );
}

export function SetUp({ onOpen }: { onOpen(): void }) {
  const [view, setView] = useState<"new" | "restore">("new");
  const [password, setPassword] = useState<[string, string]>(["", ""]);
  const [key, setKey] = useState("");
  const [typed, setTyped] = useState("");
  if (view === "restore") return <Restore onOpen={onOpen} onBack={() => setView("new")} />;
  if (!key) {
    return (
      <Page>
        <h1>Create your archive</h1>
        <p>
          Your records are encrypted on this PC with a password that only you know. Salus asks for it each time you open
          the archive.
        </p>
        <Form
          act="Create archive"
          disabled={!samePassword(password)}
          onSend={async () => {
            const made = await call<{ recovery_key: string }>("create", { password: password[0] });
            setPassword(["", ""]);
            setKey(made.recovery_key);
          }}
        >
          <NewPassword value={password} onChange={setPassword} />
        </Form>
        <p className="other">
          Do you have a Salus backup? <button className="link" onClick={() => setView("restore")}>Restore it</button>
        </p>
      </Page>
    );
  }
  return (
    <Page>
      <h1>Write down your recovery key</h1>
      <p>
        If you forget your password, this key is the only other way in. <b>Without both, nobody can open your records.</b>{" "}
        Write it on paper, twice, and keep the copies in different places. Salus shows it only now.
      </p>
      <RecoveryKey value={key} />
      <Form
        act="Check and open Salus"
        disabled={!typed}
        onSend={async () => {
          await call("check_recovery_key", { recovery_key: typed });
          onOpen();
        }}
      >
        <Input
          label="Type the key from your paper"
          value={typed}
          onChange={setTyped}
          hint="Capitals, spaces and dashes do not matter."
        />
      </Form>
      <p className="other">
        No paper at hand? <button className="link" onClick={onOpen}>Do this later</button>, with a new key from Privacy
        and security.
      </p>
    </Page>
  );
}

export function Locked({ onOpen }: { onOpen(): void }) {
  const [view, setView] = useState<"password" | "recovery" | "restore">("password");
  const [password, setPassword] = useState("");
  const [recovery, setRecovery] = useState("");
  const [fresh, setFresh] = useState<[string, string]>(["", ""]);
  if (view === "restore") return <Restore onOpen={onOpen} onBack={() => setView("password")} />;
  if (view === "recovery") {
    return (
      <Page>
        <h1>Use your recovery key</h1>
        <p>The key opens the archive and lets you choose a new password.</p>
        <Form
          act="Open archive"
          disabled={!recovery || !samePassword(fresh)}
          onCancel={() => setView("password")}
          onSend={async () => {
            await call("recover", { recovery_key: recovery, password: fresh[0] });
            onOpen();
          }}
        >
          <Input label="Recovery key" value={recovery} onChange={setRecovery} autoFocus required />
          <NewPassword value={fresh} onChange={setFresh} />
        </Form>
      </Page>
    );
  }
  return (
    <Page>
      <h1>Salus is locked</h1>
      <Form
        act="Unlock"
        disabled={!password}
        onSend={async () => {
          try {
            await call("unlock", { password });
          } finally {
            setPassword("");
          }
          onOpen();
        }}
      >
        <Input label="Password" type="password" value={password} onChange={setPassword} autoFocus />
      </Form>
      <p className="other">
        <button className="link" onClick={() => setView("recovery")}>
          Forgot your password?
        </button>
        <button className="link" onClick={() => setView("restore")}>
          Restore a backup
        </button>
      </p>
    </Page>
  );
}

interface Picked {
  name: string;
  size: number;
  created_at: string;
  salus: string;
  replaces: boolean;
}

function Restore({ onOpen, onBack }: { onOpen(): void; onBack(): void }) {
  const [picked, setPicked] = useState<Picked>();
  const [error, setError] = useState("");
  const [by, setBy] = useState<"password" | "recovery">("password");
  const [password, setPassword] = useState("");
  const [recovery, setRecovery] = useState("");
  const [fresh, setFresh] = useState<[string, string]>(["", ""]);
  const pick = () => {
    setError("");
    call<Picked>("pick_backup").then(setPicked, (e: Fault) => setError(explain(e)));
  };
  return (
    <Page>
      <h1>Restore a backup</h1>
      {!picked ? (
        <>
          <p>Choose a file whose name ends in .salusbackup, from your backup folder or external drive.</p>
          <p className="error" role="alert">
            {error}
          </p>
          <div className="actions end">
            <button onClick={onBack}>Back</button>
            <button className="main" onClick={pick}>
              Choose backup
            </button>
          </div>
        </>
      ) : (
        <>
          <dl className="facts">
            <dt>Made</dt>
            <dd>{moment(picked.created_at)}</dd>
            <dt>Size</dt>
            <dd>{size(picked.size)}</dd>
          </dl>
          {picked.replaces && (
            <p>
              The archive on this PC is set aside, not deleted. Anything you added after this backup will be missing from
              the restored one.
            </p>
          )}
          <Form
            act="Restore"
            disabled={by === "password" ? !password : !recovery || !samePassword(fresh)}
            onCancel={onBack}
            onSend={async () => {
              await call(
                "restore",
                by === "password" ? { password } : { recovery_key: recovery, new_password: fresh[0] },
              );
              onOpen();
            }}
          >
            {by === "password" ? (
              <Input
                label="Password at the time of the backup"
                type="password"
                value={password}
                onChange={setPassword}
                autoFocus
              />
            ) : (
              <>
                <Input label="Recovery key" value={recovery} onChange={setRecovery} autoFocus />
                <NewPassword value={fresh} onChange={setFresh} />
              </>
            )}
          </Form>
          <p className="other">
            <button className="link" onClick={() => setBy(by === "password" ? "recovery" : "password")}>
              {by === "password" ? "Use the recovery key instead" : "Use the password instead"}
            </button>
          </p>
        </>
      )}
    </Page>
  );
}

export const Broken = () => (
  <Page>
    <h1>Salus could not start</h1>
    <p>It cannot open its own folder. Restart your PC, then open Salus again. Your records have not been changed.</p>
  </Page>
);

export const Stumbled = ({ onAgain }: { onAgain(): void }) => (
  <Page>
    <h1>This screen failed</h1>
    <p>Your records have not been changed.</p>
    <div className="actions">
      <button className="main" onClick={onAgain}>
        Go back to Salus
      </button>
    </div>
  </Page>
);
