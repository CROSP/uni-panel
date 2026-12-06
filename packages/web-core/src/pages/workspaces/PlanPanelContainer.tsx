import { memo } from 'react';
import { CheckSquareIcon, SquareIcon } from '@phosphor-icons/react';
import type { WorkspacePlan } from 'shared/types';

interface PlanPanelContainerProps {
  plan: WorkspacePlan;
}

export const PlanPanelContainer = memo(function PlanPanelContainer({
  plan,
}: PlanPanelContainerProps) {
  return (
    <div className="flex flex-col gap-half px-base pb-base">
      <p className="text-xs text-low">
        {plan.path} · {plan.done}/{plan.steps.length}
      </p>
      <ol className="flex flex-col gap-half">
        {plan.steps.map((step, index) => (
          <li
            key={`${index}-${step.text}`}
            className="flex items-start gap-half text-sm"
          >
            {step.done ? (
              <CheckSquareIcon
                className="mt-px size-icon-base shrink-0 text-brand"
                weight="fill"
              />
            ) : (
              <SquareIcon className="mt-px size-icon-base shrink-0 text-low" />
            )}
            <span
              className={step.done ? 'text-low line-through' : 'text-normal'}
            >
              {step.text}
            </span>
          </li>
        ))}
      </ol>
    </div>
  );
});
