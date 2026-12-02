import { useState } from "react";
import { Button, Icon } from "../../components";
import { BackLink } from "../app/BackLink";
import { useCollection } from "../app/collectionStore";
import { useNavigation } from "../app/navigation";
import { RunningHead } from "../app/RunningHead";
import { DocumentList } from "../media/DocumentList";
import { blanketOf } from "./coverage";
import { RestoreFromBackupDialog } from "../restore/RestoreFromBackupDialog";
import { PolicyCard } from "./PolicyCard";
import { accessoryRecord, firearmRecord } from "./records";
import { usePolicyEditors } from "./PolicyEditors";
import "../firearms/record.css";
import "./insurance.css";

/** One policy on its own, reached from a firearm it covers. It is the same
 * card the Insurance page lists, with the same edit and delete actions,
 * which a pinned strip keeps in reach once the card's actions scroll away,
 * and beside it the policy's documents, laid out as a record page's
 * Documents column (019 FR-002). */
export function PolicyPage({ id }: { id: number }) {
  const { firearms, accessories, summary, policiesById } = useCollection();
  const { navigate, back } = useNavigation();
  const { edit, remove, dialogs } = usePolicyEditors(() => navigate({ page: "insurance" }));
  const [actions, setActions] = useState<HTMLElement | null>(null);
  const [restoring, setRestoring] = useState(false);
  const { refresh } = useCollection();
  const policy = policiesById.get(id);

  return (
    <>
      {back && (
        <div className="hd-page-back">
          <BackLink target={back} />
        </div>
      )}
      {policy ? (
        <>
          <div className="hd-record__grid hd-policy-page__grid">
            <div className="hd-record__main">
              <PolicyCard
                policy={policy}
                blanket={blanketOf(summary, policy.id)}
                summary={summary?.byPolicy.find((p) => p.policyId === policy.id)}
                firearms={firearms.filter(
                  (f) => f.insurancePolicyId === policy.id && f.status === "active",
                )}
                accessories={accessories.filter(
                  (a) => a.insurancePolicyId === policy.id && a.status === "active",
                )}
                activeRecords={[
                  ...firearms.filter((f) => f.status === "active").map(firearmRecord),
                  ...accessories.filter((a) => a.status === "active").map(accessoryRecord),
                ]}
                onEdit={() => edit(policy)}
                onDelete={() => remove(policy)}
                onRestoreFromBackup={() => setRestoring(true)}
                actionsRef={setActions}
              />
            </div>
            <aside className="hd-record__side">
              <DocumentList owner={{ kind: "policy", id: policy.id }} />
            </aside>
          </div>
          <RunningHead
            anchor={actions}
            headingId={`policy-${policy.id}`}
            title={policy.name}
            stamp={policy.policyNumber}
            actions={
              <>
                <Button size="sm" icon="pencil" onClick={() => edit(policy)}>
                  Edit
                </Button>
                <Button size="sm" icon="archive" onClick={() => setRestoring(true)}>
                  Restore from backup…
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  icon="trash"
                  aria-label={`Delete ${policy.name}`}
                  onClick={() => remove(policy)}
                />
              </>
            }
          />
        </>
      ) : (
        <div className="hd-empty hd-empty--compact">
          <Icon name="shield" size={28} />
          <p className="hd-empty__text">This policy no longer exists.</p>
        </div>
      )}
      {policy && restoring && (
        <RestoreFromBackupDialog
          open
          onOpenChange={setRestoring}
          subject={{ kind: "policy", id: policy.id, name: policy.name }}
          onRestored={() => void refresh()}
        />
      )}
      {dialogs}
    </>
  );
}
