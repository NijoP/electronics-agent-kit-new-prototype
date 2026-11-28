// BOM approval panel (schema v14, ADR-0063): decisions need the person's name, approving needs an
// MPN, a stale decision says what changed and is not counted, and every decision is one engine
// command. The view is passed in, as the `bom_approvals` IPC returns it; the Rust side is tested
// headless in src-tauri/tests/ipc.rs.
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BomApprovalPanel } from "./library/BomApprovalPanel";
import { PERSON_KEY } from "./RequirementsPanel";
import type { BomApprovalsView, Command } from "./types";

const ldo = { designators: ["U1"], manufacturer: "Advanced Monolithic Systems", mpn: "AMS1117-3.3", footprint: "SOT-223" };

const view: BomApprovalsView = {
  revision: 6,
  all_approved: false,
  orphaned: 0,
  lines: [
    { component_id: "AMS1117-3.3_SOT-223", value: "AMS1117-3.3", line: ldo, state: { state: "unapproved" }, record: null },
    {
      component_id: "R_0603",
      value: "10k",
      line: { designators: ["R1", "R2"], footprint: "R_0603" },
      state: { state: "unapproved" },
      record: null,
    },
    {
      component_id: "C_0603",
      value: "100n",
      line: { designators: ["C1"], manufacturer: "Samsung", mpn: "CL10B104KB8NNNC", footprint: "C_0603" },
      state: { state: "stale", decision: "approved", changed: ["designators"] },
      record: {
        component_id: "C_0603",
        value: "100n",
        decision: "approved",
        approver: "A. Engineer",
        at_unix_ms: 1_795_000_000_000,
        revision: 3,
        line: { designators: [], manufacturer: "Samsung", mpn: "CL10B104KB8NNNC", footprint: "C_0603" },
      },
    },
  ],
};

let sent: Command[];
const onCommand = vi.fn(async (c: Command) => {
  sent.push(c);
  return true;
});

beforeEach(() => {
  sent = [];
  localStorage.removeItem(PERSON_KEY);
});

afterEach(() => {
  cleanup();
  onCommand.mockClear();
});

describe("BomApprovalPanel", () => {
  it("needs a name, approves one line through the engine and never approves a line without an MPN", async () => {
    render(<BomApprovalPanel revision={6} busy={false} onCommand={onCommand} load={async () => view} />);
    const approve = await screen.findByRole("button", { name: "Approve AMS1117-3.3_SOT-223 AMS1117-3.3" });
    expect(approve).toHaveProperty("disabled", true);
    fireEvent.change(screen.getByLabelText("Your name"), { target: { value: " B. Buyer " } });
    fireEvent.change(screen.getByLabelText("Decision note"), { target: { value: "checked the second source" } });
    expect(approve).toHaveProperty("disabled", false);
    expect(screen.getByRole("button", { name: "Approve R_0603 10k" })).toHaveProperty("disabled", true);
    expect(screen.getByRole("button", { name: "Reject R_0603 10k" })).toHaveProperty("disabled", false);
    fireEvent.click(approve);
    expect(sent).toEqual([
      {
        type: "RecordBomApproval",
        component_id: "AMS1117-3.3_SOT-223",
        value: "AMS1117-3.3",
        decision: "approved",
        approver: "B. Buyer",
        note: "checked the second source",
      },
    ]);
  });

  it("shows a stale decision as not approved, with what changed, and can revoke it", async () => {
    localStorage.setItem(PERSON_KEY, "A. Engineer");
    render(<BomApprovalPanel revision={6} busy={false} onCommand={onCommand} load={async () => view} />);
    expect(await screen.findByText(/STALE: approved before designators changed/)).toBeTruthy();
    expect(screen.getByLabelText("Approval summary").textContent).toContain("0 of 3 line(s) approved");
    expect(screen.getByText("A. Engineer (revision 3)")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Revoke C_0603 100n" }));
    expect(sent).toEqual([{ type: "RevokeBomApproval", component_id: "C_0603", value: "100n" }]);
  });

  it("says when the view is older than the design and when it cannot be read", async () => {
    const { unmount } = render(<BomApprovalPanel revision={7} busy={false} onCommand={onCommand} load={async () => view} />);
    expect(await screen.findByText(/read at revision 6, the design is at revision 7/)).toBeTruthy();
    unmount();
    render(<BomApprovalPanel revision={7} busy={false} onCommand={onCommand} load={async () => Promise.reject("no project is open")} />);
    expect((await screen.findByRole("alert")).textContent).toContain("no project is open");
  });
});
