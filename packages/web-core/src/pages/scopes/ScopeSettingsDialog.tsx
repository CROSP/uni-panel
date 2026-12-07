import { useState } from 'react';
import NiceModal, { useModal } from '@ebay/nice-modal-react';
import { Button } from '@vibe/ui/components/Button';
import { Input } from '@vibe/ui/components/Input';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@vibe/ui/components/Dialog';
import { defineModal } from '@vibe/ui/lib/modals';
import type {
  AgentOption,
  LoopMode,
  Policy,
  PolicyOverride,
  ScopeRow,
} from 'shared/types';
import { LadderEditor } from './LadderEditor';
import { TriStateField } from './TriStateField';

export interface ScopeSettingsDialogProps {
  scope: ScopeRow;
  /// What this level would run under with nothing of its own set, so the form can show
  /// what each blank field actually means.
  inherited: Policy;
  agents: AgentOption[];
  onSave: (scope: string, config: PolicyOverride) => Promise<void>;
}

const EMPTY: PolicyOverride = {
  ladder: null,
  loop_mode: null,
  plan_first: null,
  max_iterations: null,
  max_minutes: null,
  gap_minutes: null,
  max_retries: null,
  context_percent: null,
};

const LOOP_MODES: { value: LoopMode; label: string }[] = [
  { value: 'off', label: 'Off' },
  { value: 'follow_up', label: 'Keep session' },
  { value: 'ralph', label: 'Fresh session' },
];

function scopeTitle(scope: ScopeRow): string {
  if (scope.kind === 'global') return 'All projects';
  return scope.project
    ? `${scope.environment} / ${scope.project}`
    : (scope.environment ?? scope.scope);
}

/// The whole policy in one sentence, so the dialog says what it will do rather than only
/// what each control is called.
function describe(policy: Policy): string {
  const chain = policy.ladder.length
    ? policy.ladder
        .map(
          (rung) =>
            `${rung.executor.toLowerCase()}/${rung.variant.toLowerCase()}`
        )
        .join(' → ')
    : 'whichever agent the task was started on';
  const plan = policy.plan_first ? 'plans first, then ' : '';
  const loop =
    policy.loop_mode === 'off'
      ? 'runs once'
      : `keeps going for up to ${policy.max_iterations} iterations or ${policy.max_minutes} minutes`;
  return `A task here ${plan}${loop}, moving down ${chain} as each agent fills ${policy.context_percent}% of its window.`;
}

function inheritsFrom(scope: ScopeRow): string {
  if (scope.kind === 'global') return 'the defaults in .env';
  return scope.kind === 'environment'
    ? 'All projects'
    : `${scope.environment} and All projects`;
}

interface NumberFieldProps {
  label: string;
  hint?: string;
  value: number | null;
  inherited: number;
  onChange: (value: number | null) => void;
}

function NumberField({
  label,
  hint,
  value,
  inherited,
  onChange,
}: NumberFieldProps) {
  return (
    <label className="flex items-center justify-between gap-base">
      <span className="flex flex-col">
        <span className="text-sm">{label}</span>
        {hint && <span className="text-xs text-low">{hint}</span>}
      </span>
      <Input
        type="number"
        className="w-24"
        value={value ?? ''}
        placeholder={String(inherited)}
        onChange={(e) =>
          onChange(e.target.value === '' ? null : Number(e.target.value))
        }
      />
    </label>
  );
}

const ScopeSettingsDialogImpl = NiceModal.create<ScopeSettingsDialogProps>(
  ({ scope, inherited, agents, onSave }) => {
    const modal = useModal();
    const [draft, setDraft] = useState<PolicyOverride>(
      scope.config ?? { ...EMPTY }
    );
    const [saving, setSaving] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const resolved: Policy = {
      ...inherited,
      ...Object.fromEntries(
        Object.entries(draft).filter(([, value]) => value !== null)
      ),
    };

    const set = <K extends keyof PolicyOverride>(
      key: K,
      value: PolicyOverride[K]
    ) => setDraft((prev) => ({ ...prev, [key]: value }));

    const handleSave = async () => {
      setSaving(true);
      setError(null);
      try {
        await onSave(scope.scope, draft);
        modal.hide();
      } catch (e) {
        setError(e instanceof Error ? e.message : 'Failed to save');
      } finally {
        setSaving(false);
      }
    };

    return (
      <Dialog
        open={modal.visible}
        onOpenChange={(open) => !open && modal.hide()}
      >
        <DialogContent className="sm:max-w-lg max-h-[85vh] flex flex-col gap-base">
          <DialogHeader>
            <DialogTitle>{scopeTitle(scope)}</DialogTitle>
            <DialogDescription>
              Applies to every task in {scopeTitle(scope).toLowerCase()}. Blank
              means inherited from {inheritsFrom(scope)}.
            </DialogDescription>
          </DialogHeader>

          <div className="flex flex-1 min-h-0 flex-col gap-double overflow-y-auto">
            <LadderEditor
              rungs={draft.ladder ?? null}
              inherited={inherited.ladder}
              agents={agents}
              onChange={(ladder) => set('ladder', ladder)}
            />

            <TriStateField<LoopMode>
              label="Keep going by itself"
              hint="A fresh session per step cannot run out of context; keeping the session is cheaper but relies on compaction."
              value={draft.loop_mode ?? null}
              inherited={inherited.loop_mode}
              options={LOOP_MODES}
              onChange={(mode) => set('loop_mode', mode)}
            />

            <TriStateField
              label="Plan before building"
              hint="A planning round writes PLAN.md as a checklist and commits it; the agents after it tick one box per commit. `quick:` at the start of a task skips it."
              value={
                draft.plan_first === null || draft.plan_first === undefined
                  ? null
                  : draft.plan_first
                    ? 'on'
                    : 'off'
              }
              inherited={inherited.plan_first ? 'on' : 'off'}
              options={[
                { value: 'on', label: 'On' },
                { value: 'off', label: 'Off' },
              ]}
              onChange={(value) =>
                set('plan_first', value === null ? null : value === 'on')
              }
            />

            <div className="flex flex-col gap-half border-t pt-base">
              <span className="text-sm font-medium">Stop by itself</span>
              <NumberField
                label="Iterations"
                value={draft.max_iterations ?? null}
                inherited={inherited.max_iterations}
                onChange={(v) => set('max_iterations', v)}
              />
              <NumberField
                label="Minutes"
                hint="Wall clock across an unbroken run."
                value={draft.max_minutes ?? null}
                inherited={inherited.max_minutes}
                onChange={(v) => set('max_minutes', v)}
              />
              <NumberField
                label="Crashes in a row"
                value={draft.max_retries ?? null}
                inherited={inherited.max_retries}
                onChange={(v) => set('max_retries', v)}
              />
              <NumberField
                label="Hand over at % context"
                hint="How full an agent's window has to be before the next one takes the task."
                value={draft.context_percent ?? null}
                inherited={inherited.context_percent}
                onChange={(v) => set('context_percent', v)}
              />
            </div>

            <p className="rounded bg-secondary px-base py-half text-xs text-low">
              {describe(resolved)}
            </p>

            {error && <p className="text-sm text-destructive">{error}</p>}
          </div>

          <DialogFooter>
            <Button
              variant="ghost"
              onClick={() => setDraft({ ...EMPTY })}
              disabled={saving}
            >
              Inherit everything
            </Button>
            <Button
              variant="outline"
              onClick={() => modal.hide()}
              disabled={saving}
            >
              Cancel
            </Button>
            <Button onClick={() => void handleSave()} disabled={saving}>
              {saving ? 'Saving…' : 'Save'}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    );
  }
);

export const ScopeSettingsDialog = defineModal<ScopeSettingsDialogProps, void>(
  ScopeSettingsDialogImpl
);
