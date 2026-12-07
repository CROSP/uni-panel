import { useQuery } from '@tanstack/react-query';
import { UsersThreeIcon } from '@phosphor-icons/react';
import { poolApi } from '@/shared/lib/api';
import { cn } from '@/shared/lib/utils';
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@vibe/ui/components/Popover';

function percent(value: number | null): string {
  return value === null ? '—' : `${Math.round(value)}%`;
}

/// An overnight run dies when the pool runs out, which is the one thing the panel could not
/// say. Polled rather than streamed: the proxy only reports on being asked.
export function PoolStatusBar() {
  const { data: pool } = useQuery({
    queryKey: ['pool'],
    queryFn: poolApi.get,
    refetchInterval: 60_000,
  });

  if (!pool?.configured) return null;

  const total = pool.accounts.length;
  const tone =
    pool.spare === 0
      ? 'text-destructive'
      : pool.spare <= 1
        ? 'text-warning'
        : 'text-low';

  return (
    <Popover>
      <PopoverTrigger asChild>
        <button
          type="button"
          className="flex w-full items-center gap-half px-base py-px text-xs hover:text-normal"
        >
          <UsersThreeIcon className={cn('size-icon-xs shrink-0', tone)} />
          <span className={cn('truncate', tone)}>
            {pool.spare} of {total} accounts free
          </span>
          <span className="ml-auto shrink-0 text-low truncate max-w-[9rem]">
            {pool.active?.split('@')[0]}
          </span>
        </button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-80">
        <p className="text-xs text-low pb-half">
          Switches account at {percent(pool.switch_at)} of either window.
        </p>
        <ul className="flex flex-col gap-half">
          {pool.accounts.map((account, index) => {
            const spent =
              (account.session_percent ?? 0) >= (pool.switch_at ?? 95) ||
              (account.weekly_percent ?? 0) >= (pool.switch_at ?? 95);
            return (
              <li
                key={`${account.name}-${index}`}
                className="flex items-center justify-between gap-base text-xs"
              >
                <span
                  className={cn(
                    'truncate',
                    account.active && 'text-brand',
                    spent && 'text-low line-through'
                  )}
                >
                  {account.name}
                </span>
                <span className="shrink-0 text-low tabular-nums">
                  {percent(account.session_percent)} session ·{' '}
                  {percent(account.weekly_percent)} week
                </span>
              </li>
            );
          })}
        </ul>
      </PopoverContent>
    </Popover>
  );
}
