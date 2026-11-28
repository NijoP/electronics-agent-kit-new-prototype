// Registers the unified Checks workspace (M8.8, ADR-0069) as an EDA view next to Schematic, PCB
// and 3D (see ../shell/registry.ts). The rail's Checks item opens it; "Show" on an item opens the
// editor its objects belong to, the way the Findings panel does.
import { CHECKS_VIEW, registerWorkspace } from "../shell/registry";
import { Icons } from "../shell/icons";
import { ChecksWorkspace } from "../ChecksWorkspace";

registerWorkspace({
  id: CHECKS_VIEW,
  label: "Checks",
  placement: "eda",
  icon: Icons.checks,
  order: 20,
  render: (ctx) => (
    <ChecksWorkspace
      revision={ctx.revision}
      active={ctx.active}
      onShow={
        ctx.showFinding
          ? (i) =>
              ctx.showFinding!(
                { id: i.id, rule_id: i.rule_id, severity: i.severity ?? "info", message: i.message, objects: i.objects, location: i.location ?? null, suggested_fix: i.fix ?? null },
                i.check,
              )
          : undefined
      }
    />
  ),
});
