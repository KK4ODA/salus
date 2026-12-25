import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import { call, Fault, type Line } from "./api";
import type { GarminWork } from "./garmin";
import { explain } from "./words";

export type Where =
  | { page: "dashboard" | "archive" | "privacy" | "trends" | "garmin" }
  | { page: "inbox"; id?: number }
  | { page: "library"; id?: number; at?: number; find?: string; year?: string }
  | { page: "people"; id?: number }
  | { page: "visits"; id?: number }
  /** With the number of an update, that update. */
  | { page: "updates"; id?: number };

interface Shell {
  go(to: Where): void;
  tell(text: string): void;
  /** Shows the sentence for an error, or goes to the lock screen. */
  fail(error: unknown): void;
  /** Grows when something in the archive changed. */
  change: number;
  changed(): void;
  importFiles(): void;
  importing: string | null;
  garmin: GarminWork;
}
export const ShellContext = createContext<Shell | null>(null);
export const useShell = () => useContext(ShellContext)!;

/** Loads a command's answer, again whenever the archive or `key` changes. */
export function useData<T>(name: string, args: object | null = null): T | undefined {
  const { change, fail } = useShell();
  const [data, setData] = useState<T>();
  const key = JSON.stringify([name, args]);
  useEffect(() => {
    let current = true;
    const [n, a] = JSON.parse(key) as [string, object | null];
    call<T>(n, a).then(
      (d) => current && setData(d),
      (e) => current && !(e instanceof Fault && e.code === "not_found") && fail(e),
    );
    return () => {
      current = false;
    };
  }, [key, change, fail]);
  return data;
}

/** Runs one action at a time. */
export function useAction() {
  const { fail } = useShell();
  const [busy, setBusy] = useState(false);
  const run = useCallback(
    async (job: () => Promise<unknown>) => {
      setBusy(true);
      try {
        await job();
      } catch (e) {
        fail(e);
      } finally {
        setBusy(false);
      }
    },
    [fail],
  );
  return [busy, run] as const;
}

export const Mark = ({ size = 28 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 32 32" fill="none" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" aria-hidden="true">
    <path d="M4 19c1.6 6 6.4 9 12 9s10.400-3 12-9" />
    <path d="M21.500 6.200C19.500 3.600 12 3.600 12 8.200c0 5 9 3.600 9 8.800 0 3-3.600 4.600-7 3.900" />
  </svg>
);

/** A state has a shape and a word as well as a colour. */
export const Tag = ({ is, children }: { is: "good" | "look" | "bad" | "plain"; children: ReactNode }) => (
  <span className={`tag ${is}`}>{children}</span>
);

export function Heading({ title, detail, children }: { title: string; detail?: ReactNode; children?: ReactNode }) {
  return (
    <div className="heading">
      <div>
        <h1>{title}</h1>
        {detail && <p className="quiet">{detail}</p>}
      </div>
      {children && <div className="actions">{children}</div>}
    </div>
  );
}

export function Empty({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="empty">
      <h2>{title}</h2>
      {children}
    </div>
  );
}

export function Dialog(props: { title: string; onClose(): void; wide?: boolean; children: ReactNode }) {
  const { title, onClose, children } = props;
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => ref.current?.showModal(), []);
  return (
    <dialog ref={ref} className={props.wide ? "wide" : undefined} onClose={onClose} aria-label={title}>
      <h2>{title}</h2>
      {children}
    </dialog>
  );
}

export function Confirm(props: { title: string; act: string; onYes(): void; onClose(): void; children: ReactNode }) {
  return (
    <Dialog title={props.title} onClose={props.onClose}>
      {props.children}
      <div className="actions end">
        <button onClick={props.onClose} autoFocus>
          Cancel
        </button>
        <button
          className="danger"
          onClick={() => {
            props.onYes();
            props.onClose();
          }}
        >
          {props.act}
        </button>
      </div>
    </Dialog>
  );
}

/** A form that shows its own error and stays filled in. */
export function Form(props: {
  onSend(): Promise<unknown>;
  act: string;
  disabled?: boolean;
  onCancel?(): void;
  children: ReactNode;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const send = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      await props.onSend();
    } catch (e) {
      if (alive.current) setError(explain(e));
    } finally {
      if (alive.current) setBusy(false);
    }
  };
  return (
    <form onSubmit={send}>
      {props.children}
      <p className="error" role="alert">
        {error}
      </p>
      <div className="actions end">
        {props.onCancel && (
          <button type="button" onClick={props.onCancel}>
            Cancel
          </button>
        )}
        <button className="main" disabled={busy || props.disabled}>
          {busy ? "Working…" : props.act}
        </button>
      </div>
    </form>
  );
}

export function Input(props: {
  label: string;
  value: string;
  onChange(value: string): void;
  type?: string;
  hint?: ReactNode;
  lines?: number;
  autoFocus?: boolean;
  required?: boolean;
  max?: string;
}) {
  const id = useId();
  const shared = {
    id,
    value: props.value,
    autoFocus: props.autoFocus,
    required: props.required,
    "aria-describedby": props.hint ? `${id}hint` : undefined,
    spellCheck: false,
    autoComplete: "off",
  };
  return (
    <div className="field">
      <label htmlFor={id}>{props.label}</label>
      {props.lines ? (
        <textarea {...shared} rows={props.lines} onChange={(e) => props.onChange(e.target.value)} />
      ) : (
        <input {...shared} type={props.type ?? "text"} max={props.max} onChange={(e) => props.onChange(e.target.value)} />
      )}
      {props.hint && <small id={`${id}hint`}>{props.hint}</small>}
    </div>
  );
}

/** Up and down move through a list of buttons. */
export function arrows(e: React.KeyboardEvent<HTMLElement>) {
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const all = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("button")];
  const next = all[all.indexOf(document.activeElement as HTMLButtonElement) + (e.key === "ArrowDown" ? 1 : -1)];
  if (next) {
    e.preventDefault();
    next.focus();
    next.click();
  }
}

export function DocumentState({ line }: { line: Line }) {
  if (line.same_text_as) return <Tag is="look">Same text as another</Tag>;
  if (line.reading === "no_text") return <Tag is="plain">No text found</Tag>;
  if (line.reading === "not_supported") return <Tag is="plain">Kept, cannot be shown</Tag>;
  if (line.reading !== "read") return <Tag is="look">Could not be read</Tag>;
  if (!line.date || !line.kind) return <Tag is="look">Details missing</Tag>;
  return null;
}

/** Shows found words that the core marked. */
export function Excerpt({ text }: { text: string }) {
  return text.split("\u0002").map((part, i) => {
    if (i === 0) return part;
    const [found, rest] = part.split("\u0003");
    return (
      <span key={i}>
        <mark>{found}</mark>
        {rest}
      </span>
    );
  });
}
