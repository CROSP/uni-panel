import { useMemo, useState } from 'react';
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
import type { AssignRepoScope, ScopeRepo } from 'shared/types';

export interface ScopeSetupDialogProps {
  repos: ScopeRepo[];
  onAssign: (payload: AssignRepoScope) => Promise<void>;
  onConfigureGlobal: () => void;
}

interface PlaceInputProps {
  value: string;
  listId: string;
  options: string[];
  placeholder: string;
  onCommit: (value: string) => void;
}

/// Typing a name that does not exist yet is how a new environment or project is created,
/// so the control has to accept anything while still offering what is already there.
function PlaceInput({
  value,
  listId,
  options,
  placeholder,
  onCommit,
}: PlaceInputProps) {
  const [draft, setDraft] = useState(value);

  return (
    <>
      <Input
        className="h-7 text-xs"
        list={listId}
        value={draft}
        placeholder={placeholder}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => draft !== value && onCommit(draft.trim())}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
          if (e.key === 'Escape') setDraft(value);
        }}
      />
      <datalist id={listId}>
        {options.map((option) => (
          <option key={option} value={option} />
        ))}
      </datalist>
    </>
  );
}

const ScopeSetupDialogImpl = NiceModal.create<ScopeSetupDialogProps>(
  ({ repos, onAssign, onConfigureGlobal }) => {
    const modal = useModal();
    const [search, setSearch] = useState('');
    const [error, setError] = useState<string | null>(null);

    const { environments, projects } = useMemo(
      () => ({
        environments: [
          ...new Set(repos.map((r) => r.environment).filter(Boolean)),
        ].sort() as string[],
        projects: [
          ...new Set(repos.map((r) => r.project).filter(Boolean)),
        ].sort() as string[],
      }),
      [repos]
    );

    const visible = useMemo(() => {
      const needle = search.trim().toLowerCase();
      const matches = needle
        ? repos.filter((r) => r.display_name.toLowerCase().includes(needle))
        : repos;
      return [...matches].sort((a, b) =>
        a.display_name.localeCompare(b.display_name)
      );
    }, [repos, search]);

    const assign = async (repo: ScopeRepo, patch: Partial<AssignRepoScope>) => {
      setError(null);
      try {
        await onAssign({
          repo_id: repo.id,
          environment: repo.environment,
          project: repo.project,
          ...patch,
        });
      } catch (e) {
        setError(e instanceof Error ? e.message : 'Failed to move repository');
      }
    };

    return (
      <Dialog
        open={modal.visible}
        onOpenChange={(open) => !open && modal.hide()}
      >
        <DialogContent className="sm:max-w-2xl max-h-[85vh] flex flex-col gap-base">
          <DialogHeader>
            <DialogTitle>Environments and projects</DialogTitle>
            <DialogDescription>
              A repository&apos;s label is the hierarchy: environment, then
              project, then the repository. Type a name that does not exist yet
              and it exists. Nothing else to create.
            </DialogDescription>
          </DialogHeader>

          <Input
            value={search}
            placeholder="Filter repositories…"
            onChange={(e) => setSearch(e.target.value)}
          />

          <div className="flex-1 min-h-0 overflow-y-auto">
            <div className="grid grid-cols-[1fr_auto_auto] items-center gap-half">
              <span className="text-xs text-low">Repository</span>
              <span className="text-xs text-low w-40">Environment</span>
              <span className="text-xs text-low w-40">Project</span>
              {visible.map((repo) => (
                <RepoRow
                  key={repo.id}
                  repo={repo}
                  environments={environments}
                  projects={projects}
                  onAssign={assign}
                />
              ))}
            </div>
          </div>

          {error && <p className="text-sm text-destructive">{error}</p>}

          <DialogFooter>
            <Button
              variant="outline"
              onClick={() => {
                modal.hide();
                onConfigureGlobal();
              }}
            >
              Defaults for all projects
            </Button>
            <Button onClick={() => modal.hide()}>Done</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    );
  }
);

interface RepoRowProps {
  repo: ScopeRepo;
  environments: string[];
  projects: string[];
  onAssign: (repo: ScopeRepo, patch: Partial<AssignRepoScope>) => Promise<void>;
}

function RepoRow({ repo, environments, projects, onAssign }: RepoRowProps) {
  const leaf = repo.display_name.split('/').filter(Boolean).pop() ?? repo.name;
  return (
    <>
      <span className="truncate text-sm" title={repo.display_name}>
        {leaf}
        <span className="text-low text-xs"> · {repo.display_name}</span>
      </span>
      <span className="w-40">
        <PlaceInput
          value={repo.environment ?? ''}
          listId="scope-environments"
          options={environments}
          placeholder="unfiled"
          onCommit={(environment) =>
            void onAssign(repo, { environment: environment || null })
          }
        />
      </span>
      <span className="w-40">
        <PlaceInput
          value={repo.project ?? ''}
          listId="scope-projects"
          options={projects}
          placeholder={leaf}
          onCommit={(project) =>
            void onAssign(repo, { project: project || null })
          }
        />
      </span>
    </>
  );
}

export const ScopeSetupDialog = defineModal<ScopeSetupDialogProps, void>(
  ScopeSetupDialogImpl
);
