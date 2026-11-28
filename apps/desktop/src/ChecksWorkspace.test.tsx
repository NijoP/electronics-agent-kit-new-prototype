// M8.8 (ADR-0069): the Checks workspace shows the engine's queue as it is: a rule without its
// input is UNKNOWN with "provide the missing input", never a pass; remediation is the engine's
// comparison with a baseline the person sets; "Show" hands the item to the editors.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ChecksWorkspace, stateText } from "./ChecksWorkspace";
import type { ChecksItem, ChecksWorkspaceView } from "./types";

afterEach(cleanup);

const short: ChecksItem = {
  id: "DRC-001-abc",
  check: "DRC",
  rule_id: "DRC-001",
  state: "FAIL",
  severity: "error",
  message: "Clearance 0.10 mm < 0.20 mm between t1 and t2",
  objects: ["t1", "t2"],
  location: { x: 1000, y: 2000 },
  action: "FIX_DESIGN",
  fix: "Move the tracks apart",
};
const height: ChecksItem = {
  id: "MECH-001-state",
  check: "MECH",
  rule_id: "MECH-001",
  state: "UNKNOWN",
  message: "MECH-001 is Unknown: no maximum component height is declared",
  objects: [],
  action: "PROVIDE_INPUT",
};

function view(revision: number, items: ChecksItem[], remediation: ChecksWorkspaceView["remediation"] = null): ChecksWorkspaceView {
  const counts: ChecksWorkspaceView["counts"] = {};
  for (const i of items) counts[i.action] = (counts[i.action] ?? 0) + 1;
  return { project_id: "prj_1", revision, input_sha256: "ab".repeat(32), items, by_object: {}, counts, not_implemented: ["DRC: creepage"], remediation };
}

describe("ChecksWorkspace", () => {
  it("an unevaluated rule reads as UNKNOWN, never as a pass", () => {
    expect(stateText(height)).toBe("UNKNOWN: not evaluated");
    expect(stateText({ ...height, state: "DISABLED", action: "REVIEW_DISABLED_RULE" })).toBe("DISABLED: not evaluated");
    expect(stateText(short)).toBe("ERROR");
  });

  it("lists the queue, filters by action, cross-probes and tracks remediation against the baseline", async () => {
    const load = vi
      .fn<(prev: string[] | null) => Promise<ChecksWorkspaceView>>()
      .mockResolvedValueOnce(view(3, [short, height]))
      .mockResolvedValueOnce(view(4, [short], { resolved: ["MECH-001-state"], persisting: ["DRC-001-abc"], new: [] }));
    const onShow = vi.fn();
    const r = render(<ChecksWorkspace revision={3} active onShow={onShow} load={load} />);
    const list = await screen.findByRole("list", { name: "Check items" });
    expect(load).toHaveBeenCalledWith(null);
    expect(screen.getByText("No baseline yet.")).toBeTruthy();
    const unknown = list.querySelector<HTMLElement>('li[data-id="MECH-001-state"][data-state="UNKNOWN"][data-action="PROVIDE_INPUT"]')!;
    expect(within(unknown).getByText("UNKNOWN: not evaluated")).toBeTruthy();
    expect(within(unknown).getByText("Provide the missing input")).toBeTruthy();
    expect(screen.getByText(/Not implemented \(1\)/)).toBeTruthy();
    // filter: only the item that needs a design change
    fireEvent.click(screen.getByRole("button", { name: "Fix the design 1" }));
    expect(screen.getByRole("list", { name: "Check items" }).querySelectorAll("li")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Show" }));
    expect(onShow).toHaveBeenCalledWith(short);
    fireEvent.click(screen.getByRole("button", { name: "All 2" }));
    // a new revision reads against the first load's ids: the declared input resolved MECH-001
    r.rerender(<ChecksWorkspace revision={4} active onShow={onShow} load={load} />);
    await waitFor(() => expect(screen.getByText("1 resolved")).toBeTruthy());
    expect(load).toHaveBeenLastCalledWith(["DRC-001-abc", "MECH-001-state"]);
    expect(within(screen.getByRole("list", { name: "Resolved items" })).getByText("MECH-001-state")).toBeTruthy();
    expect(screen.getByText(/Since revision 3/)).toBeTruthy();
  });

  it("reads only while shown, and says so when the read fails", async () => {
    const load = vi.fn(async () => {
      throw "no project open";
    });
    const r = render(<ChecksWorkspace revision={1} active={false} load={load} />);
    expect(load).not.toHaveBeenCalled();
    r.rerender(<ChecksWorkspace revision={1} active load={load} />);
    expect((await screen.findByRole("alert")).textContent).toContain("no project open");
  });
});
