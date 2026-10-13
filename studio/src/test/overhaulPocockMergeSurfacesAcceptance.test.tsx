import { screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { ModuleMergeQueue } from "../features/execution/ModuleMergeQueue";
import { StagePipelineProgress } from "../features/stage-pipelines/StagePipelineProgress";
import { EDITION } from "../shared/config/edition";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { fixture, mountStudio } from "./seam";

it("[overhaul-919] Pocock omits Merge progress and the module queue without reading pipelines", () => {
  expect(EDITION).toBe("pocock");
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  const pipelineRead = vi.fn();
  const execute: typeof http.executeGraphQl = async (document, variables) => {
    if (documentOperationName(document).startsWith("ExecutionModuleMergeQueue")) pipelineRead();
    return http.executeGraphQl(document, variables);
  };
  mountStudio({
    http, graphQlExecute: execute,
    children: <>
      <StagePipelineProgress issueId="child-1" moduleId="module-1" />
      <ModuleMergeQueue moduleId="module-1" />
    </>,
  });
  expect(screen.queryByRole("region", { name: "Pipeline progress" })).toBeNull();
  expect(screen.queryByRole("list", { name: "Merge queue" })).toBeNull();
  expect(pipelineRead).not.toHaveBeenCalled();
});
