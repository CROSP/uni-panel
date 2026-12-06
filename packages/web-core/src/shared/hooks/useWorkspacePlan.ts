import { useQuery } from '@tanstack/react-query';
import { workspacesApi } from '@/shared/lib/api';
import { getHostRequestScopeQueryKey } from '@/shared/lib/hostRequestScope';
import { useHostId } from '@/shared/providers/HostIdProvider';
import type { WorkspacePlan } from 'shared/types';

export const workspacePlanKeys = {
  byWorkspace: (
    workspaceId: string | undefined,
    hostId: string | null = null
  ) =>
    [
      'workspacePlan',
      getHostRequestScopeQueryKey(hostId),
      workspaceId,
    ] as const,
};

export function useWorkspacePlan(workspaceId: string | undefined) {
  const hostId = useHostId();

  return useQuery<WorkspacePlan | null>({
    queryKey: workspacePlanKeys.byWorkspace(workspaceId, hostId),
    queryFn: () => workspacesApi.getPlan(workspaceId as string),
    enabled: !!workspaceId,
    // The agent ticks boxes as it commits, so the panel has to notice without a reload.
    refetchInterval: 5000,
  });
}
