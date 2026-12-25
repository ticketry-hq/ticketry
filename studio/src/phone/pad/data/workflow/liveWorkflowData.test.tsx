import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";

import { readProjectOpen } from "../../../../features/projects/queries/readTransport";
import { usePhoneSession } from "../../../data/phoneSession";
import { connectedPhone, type ConnectedPhone } from "../../../data/testing/connectedPhone";
import { MacRefusal } from "../../../data/testing/fakePhoneLink";
import {
  BUG, DONE, IDEAS, IMPLEMENT, PHONE, READY, REVIEW, STORY, binding, rawId, sampleId, sampleProjectOpen,
} from "../../../data/testing/sampleProject";
import { PhoneLinkError } from "../../../link/phoneLink";
import { liveWorkflowData } from "./liveWorkflowData";
import type { RulesChange, StateRules } from "./workflowData";

let phone: ConnectedPhone;
const workflow = liveWorkflowData();

beforeEach(async () => {
  localStorage.clear();
  phone = await connectedPhone();
  const { answers } = phone.mac;
  answers.LaunchSkillAvailability = () => { throw new MacRefusal("not_found"); };
  // As the Mac does: every write needs the newest revision and raises it.
  const write = (apply: (variables: Record<string, any>) => unknown) => (variables: Record<string, any>) => {
    const type = typeRow(variables.issueTypeId);
    if (variables.workflowRevision !== type.workflow_revision) throw new MacRefusal("stale_revision");
    const answer = apply(variables);
    raise(variables.issueTypeId);
    return answer;
  };
  answers.UpsertWorkTrackerLaunchBinding = write((variables) => {
    const row = { ...binding(STORY, IMPLEMENT), model: null };
    return { upsert_issue_type_launch_binding: { __typename: "LaunchBinding", ...row, stage_skills: variables.stageSkills ?? [] } };
  });
  for (const [name, root] of [
    ["CreateWorkTrackerTransition", "create_issue_type_transition"],
    ["UpdateWorkTrackerTransition", "update_issue_type_transition"],
  ]) answers[name!] = write(() => ({ [root!]: { __typename: "Transition", id: 900 } }));
  answers.DeleteWorkTrackerTransition = write(() => ({ delete_issue_type_transition: true }));
});
afterEach(() => phone.stop());

const typeRow = (id: string) => phone.mac.project.issue_types.nodes.find((type) => type.id.replace(/-/g, "") === id.replace(/-/g, ""))!;
function raise(typeId: string): void {
  const { project } = phone.mac;
  phone.mac.project = {
    ...project,
    issue_types: {
      ...project.issue_types,
      nodes: project.issue_types.nodes.map((type) =>
        type === typeRow(typeId) ? { ...type, workflow_revision: type.workflow_revision + 1 } : type),
    },
  };
}

function rulesOf(state: number) {
  const { result } = renderHook(() => workflow.useStateRules(sampleId("state", state)));
  if (result.current.status !== "ready") throw new Error("The rules did not load.");
  return result.current.value;
}
const story = (state: number): StateRules =>
  rulesOf(state).types.find(({ typeId }) => typeId === sampleId("type", STORY))!;
const save = (state: number, change: RulesChange, revision = 1) => workflow.saveStateRules({
  typeId: sampleId("type", STORY),
  stateId: sampleId("state", state),
  moduleId: sampleId("module", PHONE),
  revision,
  change,
});
const readAgain = () => readProjectOpen(sampleId("project", 1), "network-only");
const WRITES = /^(Upsert|Create|Update|Delete)WorkTracker/;
const writes = () => phone.mac.calls.filter(({ name }) => WRITES.test(name));

it("shows a state's rules for every type that uses it, with the agents that are turned on", () => {
  const { types, agents, defaultAgent } = rulesOf(IMPLEMENT);
  expect(types.map(({ typeName }) => typeName)).toEqual(["Story", "Bug"]);
  expect(types[0]).toMatchObject({
    revision: 1,
    autoStart: true,
    agent: { agent: "codex", model: "sample-codex-model", effort: null, profile: null },
    prompt: "Work on it.",
  });
  expect(types[1]).toMatchObject({ typeId: sampleId("type", BUG), autoStart: false, prompt: "" });
  expect(types[0]!.moves.map(({ stateName, by }) => [stateName, by])).toEqual([
    ["Ideas", "nobody"], ["Ready", "nobody"], ["Review", "agents"], ["Done", "nobody"], ["Cancelled", "nobody"],
  ]);
  expect(agents.map(({ name }) => name)).toEqual(["Claude", "Codex"]);
  expect(defaultAgent).toBe("Claude");
});

it("sends the rest of the rules along as they were, because the Mac clears what is left out", async () => {
  const pipeline = { version: 1, steps: [] };
  const { project } = phone.mac;
  phone.mac.project = {
    ...project,
    issue_types: {
      ...project.issue_types,
      nodes: project.issue_types.nodes.map((type) => type.id !== rawId("type", STORY) ? type : {
        ...type,
        launch_bindings: {
          ...type.launch_bindings,
          nodes: type.launch_bindings.nodes.map((row) =>
            ({ ...row, required_skills: ["prepare"], stage_skills: ["tdd"], pipeline })),
        },
      }),
    },
  };
  await readAgain();
  expect(await save(IMPLEMENT, { prompt: "  Build it.  " })).toMatchObject({ ok: true });
  expect(writes()).toHaveLength(1);
  const { variables } = writes()[0]!;
  expect(variables).toMatchObject({
    workflowRevision: 1, prompt: "Build it.", modelId: rawId("model", 1), autoStart: true, subtreeRunEnabled: true,
  });
  expect(variables).toMatchObject({ stageSkills: ["tdd"], requiredSkills: ["prepare"], pipeline });
});

it("saves the agent first and then each move, each on the revision the last one left", async () => {
  phone.mac.project = sampleProjectOpen({ handoff: [[REVIEW, DONE]] });
  await readAgain();
  expect(await save(REVIEW, {
    prompt: "Review it.",
    moves: {
      [sampleId("state", DONE)]: "people",
      [sampleId("state", READY)]: "agents",
      [sampleId("state", IMPLEMENT)]: "nobody",
    },
  })).toEqual({ ok: true, revision: 5 });
  expect(writes().map(({ name, variables }) => [name, variables.workflowRevision])).toEqual([
    ["UpsertWorkTrackerLaunchBinding", 1],
    ["CreateWorkTrackerTransition", 2],
    ["UpdateWorkTrackerTransition", 3],
    // Last, so nothing is cut off on the way.
    ["DeleteWorkTrackerTransition", 4],
  ]);
  expect(writes()[2]!.variables).toMatchObject({ agentAllowed: false, handoff: true });
});

it("keeps the Mac's rules when they changed meanwhile, and says which to go on from", async () => {
  raise(rawId("type", STORY));
  const result = await save(IMPLEMENT, { autoStart: false });
  expect(result).toEqual({
    ok: false, newRevision: 2, message: expect.stringMatching(/changed meanwhile.*what you entered is kept/),
  });
  expect(story(IMPLEMENT).revision).toBe(2);
  // From there the same change is accepted.
  expect(await save(IMPLEMENT, { autoStart: false }, 2)).toEqual({ ok: true, revision: 3 });
});

it("says so when only the first part was saved", async () => {
  phone.mac.answers.UpdateWorkTrackerTransition = () => { throw new MacRefusal("not_found"); };
  const result = await save(REVIEW, { prompt: "Review it.", moves: { [sampleId("state", DONE)]: "people" } });
  expect(result).toMatchObject({ ok: false, newRevision: 2, message: expect.stringMatching(/^Part of this is saved\./) });
});

it("does not call a lost answer a failure", async () => {
  phone.mac.answers.UpsertWorkTrackerLaunchBinding = () => {
    throw new PhoneLinkError("unreachable", "Gone.");
  };
  expect(await save(IMPLEMENT, { autoStart: false })).toEqual({
    ok: false, message: "Your Mac did not answer. It may have worked, so check before trying again.",
  });
});

it("counts a write as done when only its answer was lost", async () => {
  phone.mac.answers.UpsertWorkTrackerLaunchBinding = () => {
    phone.mac.project = sampleProjectOpen({
      storyBindings: [binding(STORY, IMPLEMENT, { auto_start: false, model: rawId("model", 1) })],
    });
    throw new PhoneLinkError("unreachable", "Gone.");
  };
  expect(await save(IMPLEMENT, { autoStart: false })).toEqual({ ok: true, revision: 1 });
});

it("refuses what the Mac would refuse, before asking it", async () => {
  expect(await save(READY, { autoStart: true }))
    .toEqual({ ok: false, message: "Write a prompt first. It tells the agent what to do here." });
  // Review is the only way to Done, and Implement the only way to Review.
  expect(await save(REVIEW, { moves: { [sampleId("state", DONE)]: "nobody" } }))
    .toEqual({ ok: false, message: expect.stringMatching(/^Then no Story could reach Done/) });
  expect(writes()).toEqual([]);
});

it("takes nothing while the Mac is away", async () => {
  phone.mac.failure = new PhoneLinkError("unreachable", "Gone.");
  phone.mac.stream.end();
  await waitFor(() => expect(usePhoneSession.getState().connection.state).toBe("offline"), { timeout: 20_000 });
  expect(await save(IDEAS, { prompt: "Talk." }))
    .toEqual({ ok: false, message: "Your Mac is offline. Try again when it is back." });
  expect(writes()).toEqual([]);
});
