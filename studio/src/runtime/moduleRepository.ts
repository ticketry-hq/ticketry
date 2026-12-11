export interface BoardModuleRepository {
  readonly sourceMacId: string;
  readonly repositoryAddress: string;
}

export interface PrepareBoardModuleFolder {
  readonly moduleId: string;
  readonly sourceMacId: string;
  readonly path: string;
  readonly repositoryAddress: string;
  readonly mode: "clone" | "existing";
}
