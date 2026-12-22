import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
} from "react";
import { CodexProfilesSection } from "./CodexProfilesSection";
import { GlobalLaunchDefaultSection } from "./GlobalLaunchDefaultSection";
import type { LaunchDefaultPickerValue } from "./LaunchDefaultPicker";
import { ModelProvidersSection } from "./ModelProvidersSection";
import { validateLaunchBindingOptions } from "./launchBindingValidation";
import { useWorkflowEditorStore } from "./workflowEditorStore";
import {
  getProviderCapabilitiesSnapshot,
  updateProviderCatalog,
  useProviderCatalogHolding,
} from "./providerQueries";
import {
  launchDefaultWithoutProfile,
  withCodexProfileAdded,
  withCodexProfileRemoved,
} from "./internal/codexProfileList";
import {
  EMPTY_MODEL_CATALOG_DRAFT,
  catalogFromModelDraft,
  countOutstandingCatalogChanges,
  draftFromCatalog,
  sameModelCatalogDraft,
  type ModelCatalogDraft,
} from "./internal/modelCatalogDraft";
import {
  activatedProviderCapabilities,
  providerDeactivationBlock,
  withProviderActivation,
} from "./internal/providerActivation";
import type {
  ConfigurableProvider,
  ProviderCatalog,
} from "../../shared/api/types";
import {
  saveErrorMessage,
  useEditorLifecycle,
} from "../../shared/editorLifecycle";
import { describeModelConfigurationChanges } from "../settings/changeLedger";

export interface ModelConfigurationCommitState {
  outstandingCount: number;
  saving: boolean;
  changes: string[];
}

export interface ModelConfigurationPanelHandle {
  discard: () => void;
  save: () => void;
}

interface ModelConfigurationPanelProps {
  onCommitStateChange?: (state: ModelConfigurationCommitState) => void;
  onChangesApplied?: (changes: string[]) => void;
  onStatusChange?: (status: {
    tone: "success" | "attention" | "danger";
    text: string;
  } | null) => void;
}

interface InFlightSave {
  before: ProviderCatalog | null;
  sent: ProviderCatalog;
}

/** The provider catalog is one host-wide record. */
const CATALOG_IDENTITY = "provider-catalog";

export const ModelConfigurationPanel = forwardRef<
  ModelConfigurationPanelHandle,
  ModelConfigurationPanelProps
>(function ModelConfigurationPanel({
  onCommitStateChange,
  onChangesApplied,
  onStatusChange,
}, ref) {
  // Saved values come from the watched Apollo catalog read; the editor holds
  // only unsaved input.
  const {
    catalog,
    capabilities,
    configurableCapabilities,
    loading,
    error: loadError,
  } = useProviderCatalogHolding();
  const authoritative = useMemo(
    () => catalog ? draftFromCatalog(catalog) : undefined,
    [catalog],
  );
  const [newProfile, setNewProfile] = useState("");
  const [attention, setAttention] = useState<string | null>(null);

  // The workflow editor store still mirrors provider capabilities on load and
  // after a save, as it did before the catalog moved onto the Apollo read.
  const mirroredCapabilities = useRef(false);
  useEffect(() => {
    if (!capabilities || mirroredCapabilities.current) return;
    mirroredCapabilities.current = true;
    useWorkflowEditorStore.setState({ providerCapabilities: capabilities });
  }, [capabilities]);

  const [inFlight, setInFlight] = useState<InFlightSave | null>(null);
  const saveCatalog = async (draft: ModelCatalogDraft) => {
    const save = { before: catalog ?? null, sent: catalogFromModelDraft(draft) };
    setInFlight(save);
    try {
      const value = await updateProviderCatalog(save.sent);
      onChangesApplied?.(describeModelConfigurationChanges(save.before, value));
      useWorkflowEditorStore.setState({
        providerCapabilities: getProviderCapabilitiesSnapshot() ?? [],
      });
      return draftFromCatalog(value);
    } finally {
      setInFlight(null);
    }
  };

  const editor = useEditorLifecycle<ModelCatalogDraft>({
    identity: CATALOG_IDENTITY,
    authoritative,
    equals: sameModelCatalogDraft,
    empty: EMPTY_MODEL_CATALOG_DRAFT,
    loading: loading && !catalog,
    loadError,
    mode: "commit",
    // Same mirror validation the launch configuration form runs, so Settings
    // and the per-state form reject the same combinations before the server.
    validate: (value) => {
      const globalDefault = catalogFromModelDraft(value).global_default;
      return validateLaunchBindingOptions(
        {
          agent: globalDefault?.provider ?? null,
          model: globalDefault?.model ?? null,
          reasoning: globalDefault?.reasoning ?? null,
        },
        activatedProviderCapabilities(value.activated, configurableCapabilities),
      )?.message ?? null;
    },
    save: saveCatalog,
  });
  const { draft, status } = editor;

  const pickerCapabilities = useMemo(
    () => activatedProviderCapabilities(draft.activated, configurableCapabilities),
    [configurableCapabilities, draft.activated],
  );
  const draftCatalog = useMemo(() => catalogFromModelDraft(draft), [draft]);
  const outstandingCount = catalog
    ? countOutstandingCatalogChanges(catalog, draftCatalog)
    : 0;
  // While a save is in flight its changes stay pending until it lands, and
  // edits made meanwhile are described on top of it, so the Applied changes
  // ledger can commit exactly what the save applied.
  const changes = useMemo(
    () => inFlight
      ? [...new Set([
          ...describeModelConfigurationChanges(inFlight.before, inFlight.sent),
          ...describeModelConfigurationChanges(inFlight.sent, draftCatalog),
        ])]
      : describeModelConfigurationChanges(catalog ?? null, draftCatalog),
    [catalog, draftCatalog, inFlight],
  );

  const failure = status.outcome.kind === "failed"
    ? saveErrorMessage(status.outcome.error)
    : status.loadError
      ? saveErrorMessage(status.loadError)
      : null;
  const notice = status.outcome.kind === "saved"
    ? "Model configuration saved."
    : null;
  const statusText = failure ?? status.validation ?? attention ?? notice;
  const statusTone = status.validation || failure
    ? "danger"
    : attention
      ? "attention"
      : "success";

  useEffect(() => {
    onStatusChange?.(
      statusText ? { tone: statusTone, text: statusText } : null,
    );
  }, [onStatusChange, statusText, statusTone]);

  const toggleProvider = (provider: ConfigurableProvider, active: boolean) => {
    const blocked = providerDeactivationBlock(
      provider,
      active,
      draft.launchDefault.provider,
    );
    if (blocked) {
      // This new guard action supersedes feedback from an earlier failed save.
      editor.edit((current) => current);
      setAttention(blocked);
      return;
    }
    setAttention(null);
    editor.edit((current) => ({
      ...current,
      activated: withProviderActivation(current.activated, provider, active),
    }));
  };

  const addCodexProfile = () => {
    editor.edit((current) => ({
      ...current,
      codexProfiles: withCodexProfileAdded(current.codexProfiles, newProfile),
    }));
    setNewProfile("");
  };

  const removeCodexProfile = (profile: string) => {
    editor.edit((current) => ({
      ...current,
      codexProfiles: withCodexProfileRemoved(current.codexProfiles, profile),
      launchDefault: launchDefaultWithoutProfile(current.launchDefault, profile),
    }));
  };

  const updateDefault = (value: LaunchDefaultPickerValue) => {
    setAttention(null);
    editor.edit((current) => ({ ...current, launchDefault: value }));
  };

  useImperativeHandle(ref, () => ({
    discard: () => {
      setAttention(null);
      editor.discard();
    },
    save: () => {
      setAttention(null);
      void editor.save();
    },
  }));

  useEffect(() => {
    onCommitStateChange?.({
      outstandingCount,
      saving: status.saving,
      changes,
    });
  }, [changes, onCommitStateChange, outstandingCount, status.saving]);

  if (status.loading) {
    return <p className="text-sm text-text-muted">Loading model configuration…</p>;
  }

  return (
    <section aria-label="Model configuration" className="min-w-0 space-y-4">
      <ModelProvidersSection
        activated={draft.activated}
        savedProviders={catalog?.activated_providers}
        saving={status.saving}
        onToggle={toggleProvider}
      />

      <CodexProfilesSection
        codexProfiles={draft.codexProfiles}
        newProfile={newProfile}
        saving={status.saving}
        onNewProfileChange={setNewProfile}
        onAdd={addCodexProfile}
        onRemove={removeCodexProfile}
      />

      <GlobalLaunchDefaultSection
        providerCapabilities={pickerCapabilities}
        codexProfiles={draft.codexProfiles}
        value={draft.launchDefault}
        onChange={updateDefault}
      />

    </section>
  );
});
