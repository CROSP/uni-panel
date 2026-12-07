import { PlusIcon, XIcon, ArrowDownIcon } from '@phosphor-icons/react';
import { Button } from '@vibe/ui/components/Button';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@vibe/ui/components/Select';
import type { AgentOption, LoopRung } from 'shared/types';

interface LadderEditorProps {
  rungs: LoopRung[] | null;
  inherited: LoopRung[];
  agents: AgentOption[];
  onChange: (rungs: LoopRung[] | null) => void;
}

function variantsOf(agents: AgentOption[], executor: string): string[] {
  return agents.find((agent) => agent.executor === executor)?.variants ?? [];
}

export function LadderEditor({
  rungs,
  inherited,
  agents,
  onChange,
}: LadderEditorProps) {
  const effective = rungs ?? inherited;
  const isInherited = rungs === null;

  const replace = (index: number, rung: LoopRung) =>
    onChange(effective.map((item, i) => (i === index ? rung : item)));

  return (
    <div className="flex flex-col gap-half">
      <span className="text-sm font-medium">Agent chain</span>
      <span className="text-xs text-low">
        Each task starts at the top. When an agent fills its context window or
        crashes, the next one takes over in a fresh session — nothing to
        compact, nothing to retype.
      </span>

      {effective.length === 0 && (
        <span className="text-xs text-low opacity-70">
          No chain: a task stays on the agent it was started with.
        </span>
      )}

      <div className="flex flex-col gap-half">
        {effective.map((rung, index) => (
          <div key={index} className="flex items-center gap-half">
            <span className="w-4 text-xs text-low">{index + 1}</span>
            <Select
              value={rung.executor}
              onValueChange={(executor) =>
                replace(index, {
                  executor,
                  variant: variantsOf(agents, executor).includes(rung.variant)
                    ? rung.variant
                    : (variantsOf(agents, executor)[0] ?? 'DEFAULT'),
                })
              }
            >
              <SelectTrigger className="h-7 flex-1 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {agents.map((agent) => (
                  <SelectItem
                    key={agent.executor}
                    value={agent.executor}
                    disabled={!agent.runnable}
                  >
                    {agent.executor}
                    {!agent.runnable && (
                      <span className="text-low"> · not installed</span>
                    )}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Select
              value={rung.variant}
              onValueChange={(variant) => replace(index, { ...rung, variant })}
            >
              <SelectTrigger className="h-7 flex-1 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {variantsOf(agents, rung.executor).map((variant) => (
                  <SelectItem key={variant} value={variant}>
                    {variant}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <button
              type="button"
              aria-label="Remove agent"
              className="text-low hover:text-normal"
              onClick={() => onChange(effective.filter((_, i) => i !== index))}
            >
              <XIcon className="size-icon-xs" />
            </button>
          </div>
        ))}
      </div>

      <div className="flex items-center gap-half">
        <Button
          variant="outline"
          size="sm"
          onClick={() => {
            const executor =
              agents.find((agent) => agent.runnable)?.executor ?? 'CLAUDE_CODE';
            onChange([
              ...effective,
              {
                executor,
                variant: variantsOf(agents, executor)[0] ?? 'DEFAULT',
              },
            ]);
          }}
        >
          <PlusIcon className="size-icon-xs" />
          Add agent
        </Button>
        {!isInherited && (
          <Button variant="ghost" size="sm" onClick={() => onChange(null)}>
            <ArrowDownIcon className="size-icon-xs" />
            Inherit instead
          </Button>
        )}
        {isInherited && (
          <span className="text-xs text-low">
            Inherited — editing starts a chain of this level&apos;s own
          </span>
        )}
      </div>
    </div>
  );
}
