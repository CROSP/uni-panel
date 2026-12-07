import { useState, useMemo, useCallback, useEffect } from 'react';
import { useParams } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { useWorkspaceContext } from '@/shared/hooks/useWorkspaceContext';
import { useQuery } from '@tanstack/react-query';
import { useScratch } from '@/shared/hooks/useScratch';
import { repoApi } from '@/shared/lib/api';
import type {
  WorkspacesSidebarEnvironment,
  WorkspacesSidebarScopeSummary,
} from '@vibe/ui/components/WorkspacesSidebar';
import { useScopes } from '@/shared/hooks/useScopes';
import { ScopeSettingsDialog } from '@/pages/scopes/ScopeSettingsDialog';
import { ScopeSetupDialog } from '@/pages/scopes/ScopeSetupDialog';
import { PoolStatusBar } from '@/pages/scopes/PoolStatusBar';
import {
  ScratchType,
  type DraftWorkspaceData,
  type Policy,
} from 'shared/types';
import { splitMessageToTitleDescription } from '@/shared/lib/string';
import { cn } from '@/shared/lib/utils';
import { useIsMobile } from '@/shared/hooks/useIsMobile';
import {
  PERSIST_KEYS,
  usePersistedExpanded,
  useUiPreferencesStore,
  type WorkspacePrFilter,
  type WorkspaceSortBy,
  type WorkspaceSortOrder,
} from '@/shared/stores/useUiPreferencesStore';
import type { Workspace } from '@/shared/hooks/useWorkspaces';
import { CommandBarDialog } from '@/shared/dialogs/command-bar/CommandBarDialog';
import { SettingsDialog } from '@/shared/dialogs/settings/SettingsDialog';
import {
  WorkspacesSidebar,
  type WorkspacesSidebarPersistKeys,
} from '@vibe/ui/components/WorkspacesSidebar';
import {
  MultiSelectDropdown,
  type MultiSelectDropdownOption,
} from '@vibe/ui/components/MultiSelectDropdown';
import { PropertyDropdown } from '@vibe/ui/components/PropertyDropdown';
import { PrimaryButton } from '@vibe/ui/components/PrimaryButton';
import { IconButton } from '@vibe/ui/components/IconButton';
import {
  ButtonGroup,
  ButtonGroupItem,
} from '@vibe/ui/components/IconButtonGroup';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@vibe/ui/components/Dialog';
import {
  FunnelIcon,
  FolderIcon,
  GitPullRequestIcon,
  SortAscendingIcon,
  SortDescendingIcon,
  XIcon,
} from '@phosphor-icons/react';
import { useRemoteCloudHostsAppBarModel } from '@/shared/hooks/useRemoteCloudHosts';

export type WorkspaceLayoutMode = 'flat' | 'accordion' | 'projects';

// Fixed UUID for the universal workspace draft (same as in useCreateModeState.ts)
const DRAFT_WORKSPACE_ID = '00000000-0000-0000-0000-000000000001';

const PAGE_SIZE = 50;
const NO_PROJECT_ID = '__no_project__';

const UNFILED = 'unfiled';

/// `CLAUDE_CODE` is the executor's name; `claude` is what fits in a sidebar row.
function shortAgent(executor: string): string {
  return executor
    .toLowerCase()
    .replace(/_code$/, '')
    .replace(/_/g, ' ');
}

function ladderSignature(policy: Policy): string {
  return policy.ladder.map((r) => `${r.executor}/${r.variant}`).join(',');
}

function ladderLabel(policy: Policy): string {
  const [first, ...rest] = policy.ladder;
  if (!first) return 'no chain';
  return `${shortAgent(first.executor)}${rest.length ? ` +${rest.length}` : ''}`;
}

function limitsSignature(policy: Policy): string {
  return [
    policy.max_iterations,
    policy.max_minutes,
    policy.max_retries,
    policy.context_percent,
  ].join('/');
}

function matchesGroup(selected: string[], group?: string): boolean {
  if (selected.length === 0) {
    return true;
  }
  return selected.includes(group ?? NO_PROJECT_ID);
}
const DEFAULT_WORKSPACE_SORT = {
  sortBy: 'updated_at' as WorkspaceSortBy,
  sortOrder: 'desc' as WorkspaceSortOrder,
};

const PR_FILTER_OPTIONS: WorkspacePrFilter[] = ['all', 'has_pr', 'no_pr'];

const SORT_BY_OPTIONS: WorkspaceSortBy[] = ['updated_at', 'created_at'];

interface WorkspacesSidebarContainerProps {
  onScrollToBottom?: (behavior?: 'auto' | 'smooth') => void;
}

interface WorkspacesSortDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sortBy: WorkspaceSortBy;
  sortOrder: WorkspaceSortOrder;
  onSortByChange: (sortBy: WorkspaceSortBy) => void;
  onSortOrderChange: (sortOrder: WorkspaceSortOrder) => void;
}

function WorkspacesSortDialog({
  open,
  onOpenChange,
  sortBy,
  sortOrder,
  onSortByChange,
  onSortOrderChange,
}: WorkspacesSortDialogProps) {
  const { t } = useTranslation('common');

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md p-0">
        <div className="border-b border-border px-double pb-base pt-double">
          <DialogHeader className="space-y-half">
            <DialogTitle>
              {t('kanban.workspaceSidebar.sortDialogTitle')}
            </DialogTitle>
            <DialogDescription>
              {t('kanban.workspaceSidebar.sortDialogDescription')}
            </DialogDescription>
          </DialogHeader>
        </div>

        <div className="px-double py-double">
          <div className="flex flex-col gap-base">
            <div className="flex items-center justify-between gap-base">
              <span className="text-sm text-low">
                {t('kanban.workspaceSidebar.sortByLabel')}
              </span>
              <PropertyDropdown
                value={sortBy}
                options={SORT_BY_OPTIONS.map((option) => ({
                  value: option,
                  label:
                    option === 'updated_at'
                      ? t('kanban.workspaceSidebar.sortUpdatedAt')
                      : t('kanban.workspaceSidebar.sortCreatedAt'),
                }))}
                onChange={onSortByChange}
              />
            </div>
            <div className="flex items-center justify-between gap-base">
              <span className="text-sm text-low">
                {t('kanban.workspaceSidebar.sortOrderLabel')}
              </span>
              <ButtonGroup>
                <ButtonGroupItem
                  active={sortOrder === 'desc'}
                  onClick={() => onSortOrderChange('desc')}
                >
                  {t('kanban.sortDescending')}
                </ButtonGroupItem>
                <ButtonGroupItem
                  active={sortOrder === 'asc'}
                  onClick={() => onSortOrderChange('asc')}
                >
                  {t('kanban.sortAscending')}
                </ButtonGroupItem>
              </ButtonGroup>
            </div>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

interface WorkspacesFilterDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  projectOptions: MultiSelectDropdownOption<string>[];
  projectIds: string[];
  prFilter: WorkspacePrFilter;
  hasActiveFilters: boolean;
  onProjectFilterChange: (projectIds: string[]) => void;
  onPrFilterChange: (prFilter: WorkspacePrFilter) => void;
  onClearFilters: () => void;
}

function WorkspacesFilterDialog({
  open,
  onOpenChange,
  projectOptions,
  projectIds,
  prFilter,
  hasActiveFilters,
  onProjectFilterChange,
  onPrFilterChange,
  onClearFilters,
}: WorkspacesFilterDialogProps) {
  const { t } = useTranslation('common');

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md p-0">
        <div className="border-b border-border px-double pb-base pt-double">
          <DialogHeader className="space-y-half">
            <DialogTitle>
              {t('kanban.workspaceSidebar.filterDialogTitle')}
            </DialogTitle>
            <DialogDescription>
              {t('kanban.workspaceSidebar.filterDialogDescription')}
            </DialogDescription>
          </DialogHeader>
        </div>

        <div className="px-double py-double">
          <div className="flex flex-col items-start gap-base">
            <MultiSelectDropdown
              values={projectIds}
              options={projectOptions}
              onChange={onProjectFilterChange}
              icon={FolderIcon}
              label={t('kanban.workspaceSidebar.projectFilterLabel')}
            />
            <PropertyDropdown
              value={prFilter}
              options={PR_FILTER_OPTIONS.map((option) => ({
                value: option,
                label:
                  option === 'all'
                    ? t('kanban.workspaceSidebar.prFilterAll')
                    : option === 'has_pr'
                      ? t('kanban.workspaceSidebar.prFilterHasPr')
                      : t('kanban.workspaceSidebar.prFilterNoPr'),
              }))}
              onChange={onPrFilterChange}
              icon={GitPullRequestIcon}
              label={t('kanban.workspaceSidebar.prFilterLabel')}
            />
            {hasActiveFilters && (
              <div className="self-end">
                <PrimaryButton
                  variant="tertiary"
                  value={t('kanban.clearFilters')}
                  actionIcon={XIcon}
                  onClick={onClearFilters}
                />
              </div>
            )}
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function toTimestamp(value: string | undefined): number | null {
  if (!value) {
    return null;
  }

  const timestamp = new Date(value).getTime();
  return Number.isNaN(timestamp) ? null : timestamp;
}

function getWorkspaceSortTimestamp(
  workspace: Workspace,
  sortBy: WorkspaceSortBy
): number | null {
  if (sortBy === 'updated_at') {
    return toTimestamp(workspace.latestProcessCompletedAt);
  }

  return toTimestamp(workspace.createdAt);
}

export function WorkspacesSidebarContainer({
  onScrollToBottom = () => {},
}: WorkspacesSidebarContainerProps) {
  const {
    workspaceId: selectedWorkspaceId,
    activeWorkspaces,
    archivedWorkspaces,
    isWorkspacesListLoading,
    isCreateMode,
    selectWorkspace,
    navigateToCreate,
  } = useWorkspaceContext();

  const isMobile = useIsMobile();
  const { hosts: remoteCloudHosts } = useRemoteCloudHostsAppBarModel();
  const { hostId: routeHostId } = useParams({ strict: false });
  const setMobileActiveTab = useUiPreferencesStore((s) => s.setMobileActiveTab);
  const [searchQuery, setSearchQuery] = useState('');
  const [showArchive, setShowArchive] = usePersistedExpanded(
    PERSIST_KEYS.workspacesSidebarArchived,
    false
  );
  const [isAccordionLayout, setAccordionLayout] = usePersistedExpanded(
    PERSIST_KEYS.workspacesSidebarAccordionLayout,
    true
  );
  const [isProjectLayout, setProjectLayout] = usePersistedExpanded(
    PERSIST_KEYS.workspacesSidebarProjectLayout,
    true
  );
  const [isSortDialogOpen, setIsSortDialogOpen] = useState(false);
  const [isFilterDialogOpen, setIsFilterDialogOpen] = useState(false);
  const { t } = useTranslation('common');
  const sortDialogTitle = t('kanban.workspaceSidebar.sortButtonTitle');
  const filterDialogTitle = t('kanban.workspaceSidebar.filterButtonTitle');

  const layoutMode: WorkspaceLayoutMode = isProjectLayout
    ? 'projects'
    : isAccordionLayout
      ? 'accordion'
      : 'flat';
  // One button cycles the three views: by project, by state, then the plain list.
  const toggleLayoutMode = () => {
    if (isProjectLayout) {
      setProjectLayout(false);
      setAccordionLayout(true);
      return;
    }
    if (isAccordionLayout) {
      setAccordionLayout(false);
      return;
    }
    setProjectLayout(true);
  };

  // Workspace sidebar filters + sort
  const workspaceFilters = useUiPreferencesStore((s) => s.workspaceFilters);
  const setWorkspaceProjectFilter = useUiPreferencesStore(
    (s) => s.setWorkspaceProjectFilter
  );
  const setWorkspacePrFilter = useUiPreferencesStore(
    (s) => s.setWorkspacePrFilter
  );
  const clearWorkspaceFilters = useUiPreferencesStore(
    (s) => s.clearWorkspaceFilters
  );
  const workspaceSort = useUiPreferencesStore((s) => s.workspaceSort);
  const setWorkspaceSortBy = useUiPreferencesStore((s) => s.setWorkspaceSortBy);
  const setWorkspaceSortOrder = useUiPreferencesStore(
    (s) => s.setWorkspaceSortOrder
  );

  const { data: allRepos = [] } = useQuery({
    queryKey: ['repos', 'sidebarTree'],
    queryFn: () => repoApi.list(),
  });

  // Repositories are labelled by their path, so the folder one sits in is its group.
  // Work products land in one, side projects in another, with no second entity to keep.
  const groupOptions = useMemo<MultiSelectDropdownOption<string>[]>(() => {
    const groups = new Set<string>();
    let hasUngrouped = false;
    for (const ws of [...activeWorkspaces, ...archivedWorkspaces]) {
      if (ws.environment) {
        groups.add(ws.environment);
      } else {
        hasUngrouped = true;
      }
    }

    const options = Array.from(groups)
      .sort((a, b) => a.localeCompare(b))
      .map((group) => ({ value: group, label: group }));

    return hasUngrouped
      ? [
          ...options,
          {
            value: NO_PROJECT_ID,
            label: t('kanban.workspaceSidebar.noProject'),
          },
        ]
      : options;
  }, [activeWorkspaces, archivedWorkspaces, t]);

  const hasActiveFilters =
    workspaceFilters.projectIds.length > 0 ||
    workspaceFilters.prFilter !== 'all';
  const hasNonDefaultSort =
    workspaceSort.sortBy !== DEFAULT_WORKSPACE_SORT.sortBy ||
    workspaceSort.sortOrder !== DEFAULT_WORKSPACE_SORT.sortOrder;

  // Pagination state for infinite scroll
  const [displayLimit, setDisplayLimit] = useState(PAGE_SIZE);

  // Reset display limit when search, filter, or sort state changes
  useEffect(() => {
    setDisplayLimit(PAGE_SIZE);
  }, [searchQuery, showArchive, workspaceFilters, workspaceSort]);

  const searchLower = searchQuery.toLowerCase();
  const isSearching = searchQuery.length > 0;

  // Apply sidebar filters (project + PR), then search
  const filteredActiveWorkspaces = useMemo(() => {
    let result = activeWorkspaces;

    result = result.filter((ws) =>
      matchesGroup(workspaceFilters.projectIds, ws.environment)
    );

    // PR filter
    if (workspaceFilters.prFilter === 'has_pr') {
      result = result.filter((ws) => !!ws.prStatus);
    } else if (workspaceFilters.prFilter === 'no_pr') {
      result = result.filter((ws) => !ws.prStatus);
    }

    // Search filter
    if (searchLower) {
      result = result.filter(
        (ws) =>
          ws.name.toLowerCase().includes(searchLower) ||
          ws.branch.toLowerCase().includes(searchLower)
      );
    }

    return result;
  }, [activeWorkspaces, workspaceFilters, searchLower]);

  const filteredArchivedWorkspaces = useMemo(() => {
    let result = archivedWorkspaces;

    result = result.filter((ws) =>
      matchesGroup(workspaceFilters.projectIds, ws.environment)
    );

    if (workspaceFilters.prFilter === 'has_pr') {
      result = result.filter((ws) => !!ws.prStatus);
    } else if (workspaceFilters.prFilter === 'no_pr') {
      result = result.filter((ws) => !ws.prStatus);
    }

    if (searchLower) {
      result = result.filter(
        (ws) =>
          ws.name.toLowerCase().includes(searchLower) ||
          ws.branch.toLowerCase().includes(searchLower)
      );
    }

    return result;
  }, [archivedWorkspaces, workspaceFilters, searchLower]);

  const sortWorkspaces = useCallback(
    (workspaces: Workspace[]) =>
      [...workspaces].sort((a, b) => {
        // Always keep pinned workspaces at the top.
        if (a.isPinned !== b.isPinned) {
          return a.isPinned ? -1 : 1;
        }

        const aTimestamp = getWorkspaceSortTimestamp(a, workspaceSort.sortBy);
        const bTimestamp = getWorkspaceSortTimestamp(b, workspaceSort.sortBy);

        // Workspaces without the selected timestamp are always sorted first.
        if (aTimestamp === null && bTimestamp === null) {
          return a.name.localeCompare(b.name);
        }
        if (aTimestamp === null) {
          return -1;
        }
        if (bTimestamp === null) {
          return 1;
        }

        if (aTimestamp === bTimestamp) {
          return a.name.localeCompare(b.name);
        }

        return workspaceSort.sortOrder === 'asc'
          ? aTimestamp - bTimestamp
          : bTimestamp - aTimestamp;
      }),
    [workspaceSort.sortBy, workspaceSort.sortOrder]
  );

  const sortedActiveWorkspaces = useMemo(
    () => sortWorkspaces(filteredActiveWorkspaces),
    [filteredActiveWorkspaces, sortWorkspaces]
  );

  const sortedArchivedWorkspaces = useMemo(
    () => sortWorkspaces(filteredArchivedWorkspaces),
    [filteredArchivedWorkspaces, sortWorkspaces]
  );

  // Apply pagination (only when not searching)
  const paginatedActiveWorkspaces = useMemo(
    () =>
      isSearching
        ? sortedActiveWorkspaces
        : sortedActiveWorkspaces.slice(0, displayLimit),
    [sortedActiveWorkspaces, displayLimit, isSearching]
  );

  const paginatedArchivedWorkspaces = useMemo(
    () =>
      isSearching
        ? sortedArchivedWorkspaces
        : sortedArchivedWorkspaces.slice(0, displayLimit),
    [sortedArchivedWorkspaces, displayLimit, isSearching]
  );

  // Every environment and project that has a repository shows, with or without tasks:
  // a project you cannot see is a project you cannot start work in.
  const projectTree = useMemo<WorkspacesSidebarEnvironment[]>(() => {
    const tree = new Map<
      string,
      Map<string, { repoIds: string[]; items: Workspace[] }>
    >();

    const nodeFor = (environment: string, project: string) => {
      const projects = tree.get(environment) ?? new Map();
      tree.set(environment, projects);
      const node = projects.get(project) ?? { repoIds: [], items: [] };
      projects.set(project, node);
      return node;
    };

    for (const repo of allRepos) {
      const parts = (repo.display_name ?? repo.name)
        .split('/')
        .map((part) => part.trim())
        .filter(Boolean);
      const [environment, project] =
        parts.length >= 2 ? parts : [UNFILED, parts[0] ?? repo.name];
      nodeFor(environment, project).repoIds.push(repo.id);
    }

    for (const workspace of paginatedActiveWorkspaces) {
      nodeFor(
        workspace.environment ?? UNFILED,
        workspace.project ?? workspace.name
      ).items.push(workspace);
    }

    return Array.from(tree.entries())
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([environment, projects]) => ({
        environment,
        projects: Array.from(projects.entries())
          // Projects with work in them first; the rest stay available underneath.
          .sort(([a, x], [b, y]) =>
            x.items.length === y.items.length
              ? a.localeCompare(b)
              : y.items.length - x.items.length
          )
          .map(([project, node]) => ({ project, ...node })),
      }));
  }, [allRepos, paginatedActiveWorkspaces]);

  // Check if there are more workspaces to load
  const hasMoreWorkspaces = showArchive
    ? sortedArchivedWorkspaces.length > displayLimit
    : sortedActiveWorkspaces.length > displayLimit;

  // Handle scroll to load more
  const handleLoadMore = useCallback(() => {
    if (!isSearching && hasMoreWorkspaces) {
      setDisplayLimit((prev) => prev + PAGE_SIZE);
    }
  }, [isSearching, hasMoreWorkspaces]);

  // Read persisted draft for sidebar placeholder
  const { scratch: draftScratch, updateScratch: updateDraftScratch } =
    useScratch(ScratchType.DRAFT_WORKSPACE, DRAFT_WORKSPACE_ID);

  // Extract draft title from persisted scratch
  const persistedDraftTitle = useMemo(() => {
    const scratchData: DraftWorkspaceData | undefined =
      draftScratch?.payload?.type === 'DRAFT_WORKSPACE'
        ? draftScratch.payload.data
        : undefined;

    if (!scratchData?.message?.trim()) return undefined;
    const { title } = splitMessageToTitleDescription(
      scratchData.message.trim()
    );
    return title || 'New Workspace';
  }, [draftScratch]);

  // Handle workspace selection - scroll to bottom if re-selecting same workspace
  const handleSelectWorkspace = useCallback(
    (id: string) => {
      if (id === selectedWorkspaceId) {
        onScrollToBottom();
      } else {
        selectWorkspace(id);
      }
      if (isMobile) {
        setMobileActiveTab('chat');
      }
    },
    [
      selectedWorkspaceId,
      selectWorkspace,
      onScrollToBottom,
      isMobile,
      setMobileActiveTab,
    ]
  );

  const {
    scopes,
    repos: scopeRepos,
    agents,
    saveConfig,
    assignRepo,
  } = useScopes();

  // A badge that repeats what every other row says is noise, so a level is labelled only
  // where it actually changes something the level above decided.
  const scopeSummaries = useMemo<
    Record<string, WorkspacesSidebarScopeSummary>
  >(() => {
    const byScope = new Map(scopes.map((scope) => [scope.scope, scope]));
    const entries = scopes
      .filter((scope) => scope.kind !== 'global')
      .flatMap((scope) => {
        const parent = byScope.get(
          scope.scope.includes('/') ? scope.scope.split('/')[0] : ''
        );
        if (!parent) return [];

        const marks: string[] = [];
        if (
          ladderSignature(scope.resolved) !== ladderSignature(parent.resolved)
        ) {
          marks.push(ladderLabel(scope.resolved));
        }
        if (scope.resolved.plan_first !== parent.resolved.plan_first) {
          marks.push(scope.resolved.plan_first ? 'plan' : 'no plan');
        }
        if (scope.resolved.loop_mode !== parent.resolved.loop_mode) {
          marks.push(scope.resolved.loop_mode === 'off' ? 'once' : 'loop');
        }
        if (
          marks.length === 0 &&
          limitsSignature(scope.resolved) !== limitsSignature(parent.resolved)
        ) {
          marks.push('custom limits');
        }
        if (marks.length === 0) return [];

        return [
          [
            scope.scope,
            { label: marks.join(' · '), own: scope.config !== null },
          ] as const,
        ];
      });
    return Object.fromEntries(entries);
  }, [scopes]);

  const openScopeSettings = useCallback(
    (key: string) => {
      const scope = scopes.find((row) => row.scope === key);
      if (!scope) return;
      // What this level would run under with nothing of its own set.
      const parentKey = key.includes('/') ? key.split('/')[0] : '';
      const parent =
        key === '' ? null : scopes.find((row) => row.scope === parentKey);
      void ScopeSettingsDialog.show({
        scope,
        inherited: parent?.resolved ?? scope.resolved,
        agents,
        onSave: async (target, config) => {
          await saveConfig({ scope: target, config });
        },
      });
    },
    [scopes, agents, saveConfig]
  );

  const handleConfigureScope = useCallback(
    (environment: string, project: string | null) =>
      openScopeSettings(
        [environment, project].filter(Boolean).join('/').toLowerCase()
      ),
    [openScopeSettings]
  );

  const handleOpenScopeSetup = useCallback(() => {
    void ScopeSetupDialog.show({
      repos: scopeRepos,
      onAssign: async (payload) => {
        await assignRepo(payload);
      },
      onConfigureGlobal: () => openScopeSettings(''),
    });
  }, [scopeRepos, assignRepo, openScopeSettings]);

  // Starting a task from a project means the repositories are already chosen.
  const handleCreateInProject = useCallback(
    (repoIds: string[]) => {
      const repos = allRepos
        .filter((repo) => repoIds.includes(repo.id))
        .map((repo) => ({
          repo_id: repo.id,
          target_branch: repo.default_target_branch ?? 'main',
        }));
      void updateDraftScratch({
        payload: {
          type: 'DRAFT_WORKSPACE',
          data: {
            message: '',
            repos,
            executor_config: null,
            linked_issue: null,
            attachments: [],
          },
        },
      });
      navigateToCreate();
      if (isMobile) {
        setMobileActiveTab('chat');
      }
    },
    [
      allRepos,
      updateDraftScratch,
      navigateToCreate,
      isMobile,
      setMobileActiveTab,
    ]
  );

  const handleAddWorkspace = useCallback(() => {
    navigateToCreate();
    if (isMobile) {
      setMobileActiveTab('chat');
    }
  }, [navigateToCreate, isMobile, setMobileActiveTab]);

  const handleOpenWorkspaceActions = useCallback((workspaceId: string) => {
    CommandBarDialog.show({
      page: 'workspaceActions',
      workspaceId,
    });
  }, []);

  const sidebarPersistKeys: WorkspacesSidebarPersistKeys = {
    raisedHand: PERSIST_KEYS.workspacesSidebarRaisedHand,
    notRunning: PERSIST_KEYS.workspacesSidebarNotRunning,
    running: PERSIST_KEYS.workspacesSidebarRunning,
  };

  const searchControls = (
    <>
      <div className="shrink-0">
        <div className="flex items-stretch">
          <IconButton
            icon={
              workspaceSort.sortOrder === 'asc'
                ? SortAscendingIcon
                : SortDescendingIcon
            }
            onClick={() => setIsSortDialogOpen(true)}
            aria-label={sortDialogTitle}
            title={sortDialogTitle}
            className={cn(
              '!h-cta !px-half !py-0',
              hasNonDefaultSort && 'text-brand hover:text-brand'
            )}
            iconClassName="size-icon-lg"
          />
          <IconButton
            icon={FunnelIcon}
            onClick={() => setIsFilterDialogOpen(true)}
            aria-label={filterDialogTitle}
            title={filterDialogTitle}
            className="!h-cta !px-half !py-0"
            iconClassName={cn('size-icon-lg', hasActiveFilters && 'text-brand')}
          />
        </div>
      </div>

      <WorkspacesSortDialog
        open={isSortDialogOpen}
        onOpenChange={setIsSortDialogOpen}
        sortBy={workspaceSort.sortBy}
        sortOrder={workspaceSort.sortOrder}
        onSortByChange={setWorkspaceSortBy}
        onSortOrderChange={setWorkspaceSortOrder}
      />

      <WorkspacesFilterDialog
        open={isFilterDialogOpen}
        onOpenChange={setIsFilterDialogOpen}
        projectOptions={groupOptions}
        projectIds={workspaceFilters.projectIds}
        prFilter={workspaceFilters.prFilter}
        hasActiveFilters={hasActiveFilters}
        onProjectFilterChange={setWorkspaceProjectFilter}
        onPrFilterChange={setWorkspacePrFilter}
        onClearFilters={clearWorkspaceFilters}
      />
    </>
  );

  const activeRemoteHost = useMemo(() => {
    if (remoteCloudHosts.length === 0 || !routeHostId) {
      return null;
    }

    return remoteCloudHosts.find((host) => host.id === routeHostId) ?? null;
  }, [routeHostId, remoteCloudHosts]);

  const handleOpenRemoteHostSettings = useCallback(() => {
    void SettingsDialog.show({
      initialSection: 'relay',
      ...(routeHostId ? { initialState: { hostId: routeHostId } } : {}),
    });
  }, [routeHostId]);

  return (
    <WorkspacesSidebar
      workspaces={paginatedActiveWorkspaces}
      totalWorkspacesCount={activeWorkspaces.length}
      archivedWorkspaces={paginatedArchivedWorkspaces}
      isLoading={isWorkspacesListLoading}
      selectedWorkspaceId={selectedWorkspaceId ?? null}
      onSelectWorkspace={handleSelectWorkspace}
      searchQuery={searchQuery}
      onSearchChange={setSearchQuery}
      onAddWorkspace={handleAddWorkspace}
      isCreateMode={isCreateMode}
      draftTitle={persistedDraftTitle}
      onSelectCreate={navigateToCreate}
      showArchive={showArchive}
      onShowArchiveChange={setShowArchive}
      layoutMode={layoutMode}
      projectTree={projectTree}
      onCreateInProject={handleCreateInProject}
      scopeSummaries={scopeSummaries}
      onConfigureScope={handleConfigureScope}
      onOpenScopeSetup={handleOpenScopeSetup}
      onToggleLayoutMode={toggleLayoutMode}
      onLoadMore={handleLoadMore}
      hasMoreWorkspaces={hasMoreWorkspaces && !isSearching}
      searchControls={searchControls}
      headerSlot={<PoolStatusBar />}
      onOpenWorkspaceActions={handleOpenWorkspaceActions}
      persistKeys={sidebarPersistKeys}
      activeRemoteHost={activeRemoteHost}
      onOpenRemoteHostSettings={handleOpenRemoteHostSettings}
    />
  );
}
