import { Component, useCallback, useEffect, useState, type ReactNode } from "react";
import { call, onLocked, type State } from "./api";
import { Archive } from "./Archive";
import { forgetPictures } from "./DocumentView";
import { Broken, Disclaimer, Locked, SetUp, Stumbled } from "./Start";

/** An error in one screen must not leave an empty window. */
export class Net extends Component<{ children: ReactNode }, { fell: boolean }> {
  state = { fell: false };
  static getDerivedStateFromError = () => ({ fell: true });
  render = () => (this.state.fell ? <Stumbled onAgain={() => this.setState({ fell: false })} /> : this.props.children);
}

export function App() {
  const [state, setState] = useState<State | "broken">();
  const refresh = useCallback(
    () =>
      call<State>("state").then(
        (s) => {
          // Nothing of the archive stays behind in the window.
          if (s.stage !== "open") forgetPictures();
          setState(s);
        },
        () => setState("broken"),
      ),
    [],
  );
  useEffect(() => {
    void refresh();
    onLocked(refresh);
  }, [refresh]);

  if (!state) return null;
  if (state === "broken") return <Broken />;
  switch (state.stage) {
    case "disclaimer":
      return <Disclaimer text={state.disclaimer} onAccept={refresh} />;
    case "setup":
      return <SetUp onOpen={refresh} />;
    case "locked":
      return <Locked onOpen={refresh} />;
    case "open":
      return <Archive state={state} onLock={refresh} />;
  }
}
