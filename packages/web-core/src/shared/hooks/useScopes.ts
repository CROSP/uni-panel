import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { scopeApi } from '@/shared/lib/api';
import type { AssignRepoScope, PolicyOverride } from 'shared/types';

const SCOPES_KEY = ['scopes'];

export function useScopes() {
  const queryClient = useQueryClient();
  const query = useQuery({ queryKey: SCOPES_KEY, queryFn: scopeApi.get });

  // Relabelling a repository changes the tree the sidebar draws from, not just this view.
  const invalidate = () => {
    void queryClient.invalidateQueries({ queryKey: SCOPES_KEY });
    void queryClient.invalidateQueries({ queryKey: ['repos'] });
  };

  const saveConfig = useMutation({
    mutationFn: (payload: { scope: string; config: PolicyOverride }) =>
      scopeApi.saveConfig(payload),
    onSuccess: invalidate,
  });

  const assignRepo = useMutation({
    mutationFn: (payload: AssignRepoScope) => scopeApi.assignRepo(payload),
    onSuccess: invalidate,
  });

  return {
    scopes: query.data?.scopes ?? [],
    repos: query.data?.repos ?? [],
    agents: query.data?.agents ?? [],
    isLoading: query.isLoading,
    saveConfig: saveConfig.mutateAsync,
    assignRepo: assignRepo.mutateAsync,
  };
}
