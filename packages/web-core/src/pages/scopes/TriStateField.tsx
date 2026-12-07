import { cn } from '@/shared/lib/utils';

interface TriStateFieldProps<T extends string> {
  label: string;
  hint?: string;
  value: T | null;
  inherited: T;
  options: { value: T; label: string }[];
  onChange: (value: T | null) => void;
}

/// Inheriting is a choice like any other, so it sits in the same row as the answers.
export function TriStateField<T extends string>({
  label,
  hint,
  value,
  inherited,
  options,
  onChange,
}: TriStateFieldProps<T>) {
  const choices: { key: string; label: string; selected: boolean }[] = [
    {
      key: '__inherit',
      label: `Inherit (${options.find((o) => o.value === inherited)?.label ?? inherited})`,
      selected: value === null,
    },
    ...options.map((option) => ({
      key: option.value,
      label: option.label,
      selected: value === option.value,
    })),
  ];

  return (
    <div className="flex flex-col gap-half">
      <span className="text-sm font-medium">{label}</span>
      {hint && <span className="text-xs text-low">{hint}</span>}
      <div className="flex flex-wrap gap-half">
        {choices.map((choice) => (
          <button
            key={choice.key}
            type="button"
            onClick={() =>
              onChange(choice.key === '__inherit' ? null : (choice.key as T))
            }
            className={cn(
              'rounded border px-base py-px text-xs',
              choice.selected
                ? 'border-brand text-brand'
                : 'border-transparent bg-secondary text-low hover:text-normal'
            )}
          >
            {choice.label}
          </button>
        ))}
      </div>
    </div>
  );
}
