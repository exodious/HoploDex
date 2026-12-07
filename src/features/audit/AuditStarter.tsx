// A test's way to begin a run inside the shell's providers (036 US1 to US5).

import { useEffect, useRef, type ReactNode } from "react";
import { useAudit } from "./auditContext";
import type { AuditCandidate } from "./auditRun";

export function AuditStarter({
  kind,
  candidates,
  children,
}: {
  kind: "firearm" | "accessory";
  candidates: AuditCandidate[];
  children: ReactNode;
}) {
  const audit = useAudit();
  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    audit.start(kind, candidates);
  });
  return audit.run(kind) ? <>{children}</> : null;
}
