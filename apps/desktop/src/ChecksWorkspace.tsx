// Unified Checks workspace (M8.8, ADR-0069): one queue of every ERC, DRC, MECH and DFM finding of
// the current revision and every rule that could not be evaluated, read through the
// `checks_workspace` IPC. A rule without its input is an item to act on, shown with its state
// (UNKNOWN, needs human approval, disabled), never as a pass. Remediation is the engine's
// comparison of this revision's items with a baseline the person sets: which items a change
// resolved, which persist and which are new. The workspace computes nothing itself and edits
// nothing; "Show" cross-probes to the objects an item names.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "./api";
import type { CheckAction, ChecksItem, ChecksWorkspaceView } from "./types";

export const ACTION_LABEL: Record<CheckAction, string> = {
  FIX_DESIGN: "Fix the design",
  PROVIDE_INPUT: "Provide the missing input",
  HUMAN_REVIEW: "Human review",
  REVIEW_DISABLED_RULE: "Disabled rule",
  NOTE: "Note",
};
const ACTIONS = Object.keys(ACTION_LABEL) as CheckAction[];

/** The item's state in words; an unevaluated rule says so and never reads as a pass. */
export function stateText(i: ChecksItem): string {
  if (i.severity) return i.severity.toUpperCase();
  switch (i.state) {
    case "UNKNOWN":
      return "UNKNOWN: not evaluated";
    case "REQUIRES_HUMAN_APPROVAL":
      return "NEEDS HUMAN APPROVAL";
    case "DISABLED":
      return "DISABLED: not evaluated";
    default:
      return i.state;
  }
}

interface Props {
  /** Revision of the open design; null when no project is open. */
  revision: number | null;
  /** The workspace stays mounted while hidden: it reads only while shown. */
  active: boolean;
  /** Cross-probe to the objects an item names (opens the editor, selects and zooms). */
  onShow?: (item: ChecksItem) => void;
  load?: (previousIds: string[] | null) => Promise<ChecksWorkspaceView>;
}

interface Baseline {
  revision: number;
  ids: string[];
}

export function ChecksWorkspace({ revision, active, onShow, load = api.checksWorkspace }: Props) {
  const [view, setView] = useState<ChecksWorkspaceView | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Item ids of the run remediation is measured against, and the revision it was taken at. A
  // ref as well, so a revision change reads against the baseline without re-running on it.
  const [baseline, setBaselineState] = useState<Baseline | null>(null);
  const baselineRef = useRef<Baseline | null>(null);
  const setBaseline = (b: Baseline) => {
    baselineRef.current = b;
    setBaselineState(b);
  };
  const [filter, setFilter] = useState<CheckAction | null>(null);
  // Only the latest read is shown: an older answer arriving last is dropped, not displayed.
  const seq = useRef(0);

  const read = useCallback(
    (ids: string[] | null) => {
      const n = ++seq.current;
      return load(ids).then(
        (v) => {
          if (n !== seq.current) return null;
          setView(v);
          setError(null);
          return v;
        },
        (e: unknown) => {
          if (n === seq.current) setError(String(e));
          return null;
        },
      );
    },
    [load],
  );

  useEffect(() => {
    if (!active || revision === null) return;
    void read(baselineRef.current?.ids ?? null).then((v) => {
      if (v && !baselineRef.current) setBaseline({ revision: v.revision, ids: v.items.map((i) => i.id) });
    });
  }, [active, revision, read]);

  const items = useMemo(() => (view ? view.items.filter((i) => !filter || i.action === filter) : []), [view, filter]);
  if (revision === null) {
    return (
      <section className="checks-ws" aria-label="Checks">
        <p className="muted">Open a project to see its checks.</p>
      </section>
    );
  }
  if (error) {
    return (
      <section className="checks-ws" aria-label="Checks">
        <p role="alert" className="error">
          Checks could not be read: {error}
        </p>
      </section>
    );
  }
  if (!view) {
    return (
      <section className="checks-ws" aria-label="Checks">
        <p className="muted">Running ERC, DRC, MECH and DFM…</p>
      </section>
    );
  }
  const rem = view.remediation;
  const newIds = new Set(rem?.new ?? []);
  const resetBaseline = () => {
    const ids = view.items.map((i) => i.id);
    setBaseline({ revision: view.revision, ids });
    void read(ids);
  };
  return (
    <section className="checks-ws" aria-label="Checks" data-revision={view.revision}>
      <header className="checks-head">
        <h2>Checks · revision {view.revision}</h2>
        {view.revision !== revision && <span className="muted">Stale: the design is at revision {revision}.</span>}
        <span className="muted mono" title="SHA-256 of the design these results were computed from">
          {view.input_sha256.slice(0, 12)}
        </span>
      </header>
      <div className="checks-filters" role="group" aria-label="Filter by next action">
        <button type="button" aria-pressed={filter === null} onClick={() => setFilter(null)}>
          All {view.items.length}
        </button>
        {ACTIONS.map((a) => (
          <button key={a} type="button" data-action={a} aria-pressed={filter === a} disabled={!view.counts[a]} onClick={() => setFilter(a)}>
            {ACTION_LABEL[a]} {view.counts[a] ?? 0}
          </button>
        ))}
      </div>
      <section className="checks-remediation" aria-label="Remediation">
        {rem && baseline ? (
          <p>
            Since revision {baseline.revision}: <strong data-count="resolved">{rem.resolved.length} resolved</strong> ·{" "}
            <span data-count="persisting">{rem.persisting.length} still open</span> · <span data-count="new">{rem.new.length} new</span>
          </p>
        ) : (
          <p className="muted">No baseline yet.</p>
        )}
        <button type="button" onClick={resetBaseline} title="Measure later changes against the items of this revision">
          Set baseline to revision {view.revision}
        </button>
        {rem && rem.resolved.length > 0 && (
          <ul aria-label="Resolved items" className="checks-resolved">
            {rem.resolved.map((id) => (
              <li key={id} className="mono">
                {id}
              </li>
            ))}
          </ul>
        )}
      </section>
      {items.length === 0 ? (
        <p className="muted">{view.items.length === 0 ? "No findings and every rule was evaluated." : "No item needs this action."}</p>
      ) : (
        <ol className="checks-items" aria-label="Check items">
          {items.map((i) => (
            <li key={i.id} data-id={i.id} data-action={i.action} data-state={i.state} data-new={newIds.has(i.id) ? "1" : undefined}>
              <div className="checks-row">
                <span className="badge" data-severity={i.severity ?? "none"}>
                  {stateText(i)}
                </span>
                <strong>
                  {i.check} · {i.rule_id}
                </strong>
                <span className="muted">{ACTION_LABEL[i.action]}</span>
              </div>
              <p className="checks-msg">{i.message}</p>
              {i.fix && <p className="muted">Fix: {i.fix}</p>}
              {i.objects.length > 0 && (
                <p className="checks-objects">
                  <span className="mono">{i.objects.join(", ")}</span>{" "}
                  {onShow && (
                    <button type="button" onClick={() => onShow(i)}>
                      Show
                    </button>
                  )}
                </p>
              )}
            </li>
          ))}
        </ol>
      )}
      {view.not_implemented.length > 0 && (
        <details className="checks-ni">
          <summary>Not implemented ({view.not_implemented.length}): not checked, never a pass</summary>
          <ul>
            {view.not_implemented.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}
