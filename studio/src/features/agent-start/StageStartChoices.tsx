import { useRef, useState } from "react";
import { IconChevronDown } from "../../shared/ui/icons";
import { saveLaunchChoice, savedForStage, useLaunchChoices, type SavedLaunch } from "../settings";
import { effortDisplayName } from "./modelNames";
import { ModelPicker } from "./ModelPicker";
import { MacIcon, ProviderMark } from "./startIcons";
import { StartMenu } from "./StartMenu";
import { refreshStaleStartOptions } from "./startOptions";
import { choiceOf, findChoice, missingModelTitle, modelTitle, supportedEffort } from "./startModel";
import { CONTROL, OUTLINED } from "./startStyles";
import { reportChoiceSave, useFavoriteModels } from "./useFavoriteModels";
import { useStartMacs } from "./useStartMacs";

/**
 * A person's own model and Mac for one stage, each following the default
 * until set. They sit apart from the stage's shared configuration, which
 * everyone on the Board gets.
 */
export function StageStartChoices({ issueTypeId, stateId, stageName }: {
  readonly issueTypeId: string; readonly stateId: string; readonly stageName: string;
}) {
  const saved = savedForStage(useLaunchChoices(), issueTypeId, stateId) ?? {};
  const { favorites, toggleFavorite } = useFavoriteModels();
  const { macs } = useStartMacs(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const [picking, setPicking] = useState(false);
  const mac = macs.find((option) => option.macId !== null && option.macId === saved.macId) ?? macs[0]!;
  const found = saved.choice ? findChoice(mac.accounts, saved.choice) : null;
  const missing = Boolean(saved.choice && !found && mac.models === "known");
  const efforts = found?.model.efforts ?? [];
  const effort = saved.choice?.reasoning;

  const save = (next: SavedLaunch) =>
    void saveLaunchChoice({ kind: "stage", issueTypeId, stateId }, Object.keys(next).length > 0 ? next : null)
      .catch(reportChoiceSave);
  const { choice: _choice, ...withoutChoice } = saved;
  const { macId: _macId, ...withoutMac } = saved;
  const title = !saved.choice ? "Same as above" : found ? modelTitle(found) : missingModelTitle(saved.choice, macs);

  return (
    <fieldset className="border border-pane-border px-3 pb-3 pt-1.5">
      <legend className="px-1 text-sm font-bold text-text-primary">Your own choice for {stageName}</legend>
      <p className="text-sm text-text-muted">
        Used when you start this stage, and when it starts by itself. Other people keep the setting above.
      </p>
      <div className="mt-2 grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-2 text-sm">
        <span className="text-text-secondary">Model</span>
        <span className="flex min-w-0 flex-wrap items-center gap-2">
          <button
            ref={trigger}
            type="button"
            aria-label={`Your model for ${stageName}: ${title}`}
            aria-haspopup="dialog"
            aria-expanded={picking}
            onClick={() => {
              refreshStaleStartOptions();
              setPicking((value) => !value);
            }}
            className={`${CONTROL} border border-pane-border text-text-primary`}
          >
            {saved.choice ? <ProviderMark provider={saved.choice.provider} /> : null}
            <span className="truncate">{title}</span>
            <IconChevronDown size={12} className="flex-none text-text-muted" />
          </button>
          {saved.choice && efforts.length > 0 ? (
            <StartMenu
              title="Effort"
              label={`Your effort for ${stageName}: ${effort ? effortDisplayName(effort) : "Default"}`}
              items={efforts.map(({ id, label }) => ({
                key: id, label, checked: id === effort,
                onChoose: () => { if (found) save({ ...saved, choice: choiceOf(found, id) }); },
              }))}
            >
              {efforts.find(({ id }) => id === effort)?.label ?? "Default"}
            </StartMenu>
          ) : null}
          {saved.choice ? (
            <button type="button" className={OUTLINED} onClick={() => save(withoutChoice)}>Use the one above</button>
          ) : null}
        </span>
        <span className="text-text-secondary">Run on</span>
        <span className="min-w-0">
          <StartMenu
            title="Run on"
            label={`Your Mac for ${stageName}: ${saved.macId ? mac.name : "This Mac (default)"}`}
            items={[
              { key: "default", label: "This Mac (default)", description: "Whichever Mac you start it from", checked: !saved.macId, onChoose: () => save(withoutMac) },
              ...macs.filter((option) => option.macId !== null).map((option) => ({
                key: option.macId!, label: option.name, icon: <MacIcon name={option.name} />,
                checked: option.macId === saved.macId,
                onChoose: () => save({ ...saved, macId: option.macId! }),
              })),
            ]}
          >
            <span className="truncate">{saved.macId ? mac.name : "This Mac (default)"}</span>
          </StartMenu>
        </span>
      </div>
      {missing ? (
        <p role="status" className="mt-2 border-l-2 border-lifecycle-attention pl-3 text-sm text-text-primary">
          ! {mac.name} doesn’t have {title}. Runs wait until you pick another model or Mac.
        </p>
      ) : null}
      {picking ? (
        <ModelPicker
          mac={mac}
          current={found}
          favorites={favorites}
          triggerRef={trigger}
          onChoose={(next) => save({ ...saved, choice: choiceOf(next, supportedEffort(next.model, effort)) })}
          onToggleFavorite={toggleFavorite}
          onClose={() => setPicking(false)}
        />
      ) : null}
    </fieldset>
  );
}
