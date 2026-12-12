// BOM approvals (schema v14, ADR-0063; roadmap M5.8): a person's decision per BOM line, read
// through the `bom_approvals` IPC and written only through engine commands (`RecordBomApproval`,
// `RevokeBomApproval`). A decision covers the line as it was when it was made: once the part,
// footprint, supplier part number or designators change, the line shows STALE and is not approved.
// An approval is about the part choice; it says nothing about stock or price.
import { useEffect, useState } from "react";
import { api } from "../api";
import { PERSON_KEY } from "../RequirementsPanel";
import type { ApprovalState, BomApprovalsView, BomDecision, Command, LineApproval } from "../types";

interface Props {
  /** Revision of the open design: the view is read again whenever it changes. */
  revision: number;
  busy: boolean;
  /** Runs one engine command; resolves to whether it was accepted (the workspace reports why not). */
  onCommand: (c: Command) => Promise<boolean>;
  /** Reads the view (the IPC by default; tests pass their own). */
  load?: () => Promise<BomApprovalsView>;
}

export function stateText(s: ApprovalState): string {
  switch (s.state) {
    case "unapproved":
      return "not approved";
    case "approved":
      return "approved";
    case "rejected":
      return "REJECTED";
    case "stale":
      return `STALE: ${s.decision} before ${s.changed.join(", ")} changed; decide again`;
    case "orphaned":
      return "decision for a line no longer in the schematic";
  }
}

function part(l: LineApproval): string {
  const s = l.line ?? l.record?.line;
  if (!s) return l.value;
  return s.mpn ? `${s.manufacturer ?? "?"} ${s.mpn}` : `${l.value} (no MPN)`;
}

export function BomApprovalPanel({ revision, busy, onCommand, load = api.bomApprovals }: Props) {
  const [view, setView] = useState<BomApprovalsView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [person, setPerson] = useState(() => localStorage.getItem(PERSON_KEY) ?? "");
  const [note, setNote] = useState("");

  useEffect(() => {
    let live = true;
    load()
      .then((v) => live && (setView(v), setError(null)))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [revision, load]);

  if (error)
    return (
      <section className="mfg" aria-label="BOM approvals">
        <p role="alert" className="error">
          BOM approvals could not be read: {error}
        </p>
      </section>
    );
  if (!view)
    return (
      <section className="mfg" aria-label="BOM approvals">
        <p className="muted">Reading the BOM approvals…</p>
      </section>
    );

  const name = person.trim();
  const needName = name ? undefined : "Enter your name first: a decision records who made it";
  const decide = (l: LineApproval, decision: BomDecision) =>
    void onCommand({
      type: "RecordBomApproval",
      component_id: l.component_id,
      value: l.value,
      decision,
      approver: name,
      note: note.trim() || null,
    });
  const revoke = (l: LineApproval) => void onCommand({ type: "RevokeBomApproval", component_id: l.component_id, value: l.value });
  const current = view.lines.filter((l) => l.line);
  const approved = current.filter((l) => l.state.state === "approved").length;

  return (
    <section className="mfg" aria-label="BOM approvals">
      <h2>BOM approvals</h2>
      <p className="muted">
        A person&apos;s decision on the part choice for each line. It is not verification and says nothing about stock or
        price. A line that changed since its decision is not approved.
      </p>
      {view.revision !== revision && <p className="muted">Stale: read at revision {view.revision}, the design is at revision {revision}.</p>}
      <label>
        Your name{" "}
        <input
          aria-label="Your name"
          value={person}
          placeholder="who decides"
          onChange={(e) => {
            setPerson(e.target.value);
            localStorage.setItem(PERSON_KEY, e.target.value);
          }}
        />
      </label>
      <label>
        Note (optional) <input aria-label="Decision note" value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      <p aria-label="Approval summary">
        {approved} of {current.length} line(s) approved{view.all_approved ? " · every line is approved" : ""}
        {view.orphaned ? ` · ${view.orphaned} decision(s) for lines no longer in the schematic` : ""}
      </p>
      <table aria-label="BOM approval lines">
        <thead>
          <tr>
            <th>Designators</th>
            <th>Part</th>
            <th>State</th>
            <th>Decided by</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {view.lines.map((l) => {
            const noMpn = !l.line?.mpn || !l.line?.manufacturer;
            const label = `${l.component_id} ${l.value}`;
            return (
              <tr key={`${l.component_id}|${l.value}`}>
                <td>{(l.line ?? l.record?.line)?.designators.join(", ")}</td>
                <td>{part(l)}</td>
                <td>{stateText(l.state)}</td>
                <td>{l.record ? `${l.record.approver} (revision ${l.record.revision})` : "nobody"}</td>
                <td>
                  {l.line && (
                    <>
                      <button
                        type="button"
                        aria-label={`Approve ${label}`}
                        disabled={busy || !!needName || noMpn}
                        title={needName ?? (noMpn ? "Unavailable: the line has no manufacturer and MPN to approve" : undefined)}
                        onClick={() => decide(l, "approved")}
                      >
                        Approve
                      </button>
                      <button
                        type="button"
                        aria-label={`Reject ${label}`}
                        disabled={busy || !!needName}
                        title={needName}
                        onClick={() => decide(l, "rejected")}
                      >
                        Reject
                      </button>
                    </>
                  )}
                  {l.record && (
                    <button type="button" aria-label={`Revoke ${label}`} disabled={busy} onClick={() => revoke(l)}>
                      Revoke
                    </button>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}
