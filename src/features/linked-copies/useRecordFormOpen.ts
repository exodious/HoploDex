import { useEffect } from "react";
import type { SessionScope } from "../session/sessionScope";
import { setRecordFormOpen } from "./linkedCopiesService";

// Changes from other copies wait while a record form is open and apply once it
// closes (042 FR-007), so each form that saves records reports itself here.
// More than one can be open at once (a form over a form): the backend hears
// "open" with the first and "closed" with the last.
let open = 0;

function report(scope: SessionScope, value: boolean) {
  // A scope that has ended refuses; there is nothing left to tell.
  void setRecordFormOpen(scope, value).catch(() => {});
}

/** Tells the backend a record form is open for as long as the caller is mounted. */
export function useRecordFormOpen(scope: SessionScope) {
  useEffect(() => {
    if (++open === 1) report(scope, true);
    return () => {
      if (--open === 0) report(scope, false);
    };
  }, [scope]);
}
