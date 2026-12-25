export type Maybe<T> = T | null;
export type InputMaybe<T> = Maybe<T>;
/** All built-in and custom scalars, mapped to their actual values */
export type Scalars = {
  ID: { input: string; output: string; }
  String: { input: string; output: string; }
  Boolean: { input: boolean; output: boolean; }
  Int: { input: number; output: number; }
  Float: { input: number; output: number; }
  Json: { input: unknown; output: unknown; }
};

export type AgentExecutions = {
  __typename?: 'AgentExecutions';
  agentRun?: Maybe<AgentRuns>;
  agentRunId: Scalars['String']['output'];
  cancelRequested: Scalars['Boolean']['output'];
  createdAt: Scalars['String']['output'];
  error?: Maybe<Scalars['String']['output']>;
  goalsRevision?: Maybe<Scalars['String']['output']>;
  id: Scalars['String']['output'];
  outputType: Scalars['String']['output'];
  sprint?: Maybe<WorktrackerSprint>;
  sprintId: Scalars['String']['output'];
  state: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
};

export type AgentExecutionsConnection = {
  __typename?: 'AgentExecutionsConnection';
  edges: Array<AgentExecutionsEdge>;
  nodes: Array<AgentExecutions>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type AgentExecutionsEdge = {
  __typename?: 'AgentExecutionsEdge';
  cursor: Scalars['String']['output'];
  node: AgentExecutions;
};

export type AgentExecutionsFilterInput = {
  agentRunId?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<AgentExecutionsFilterInput>>;
  cancelRequested?: InputMaybe<BooleanFilterInput>;
  createdAt?: InputMaybe<TextFilterInput>;
  error?: InputMaybe<StringFilterInput>;
  goalsRevision?: InputMaybe<TextFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<AgentExecutionsFilterInput>;
  or?: InputMaybe<Array<AgentExecutionsFilterInput>>;
  outputType?: InputMaybe<StringFilterInput>;
  sprintId?: InputMaybe<StringFilterInput>;
  state?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type AgentExecutionsHavingInput = {
  agentRun?: InputMaybe<AgentRunsFilterInput>;
  sprint?: InputMaybe<WorktrackerSprintFilterInput>;
};

export type AgentExecutionsOrderInput = {
  agentRunId?: InputMaybe<OrderByEnum>;
  cancelRequested?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  error?: InputMaybe<OrderByEnum>;
  goalsRevision?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  outputType?: InputMaybe<OrderByEnum>;
  sprintId?: InputMaybe<OrderByEnum>;
  state?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type AgentRunCreateInput = {
  chatEnvironmentId?: InputMaybe<Scalars['String']['input']>;
  clientRequestId: Scalars['String']['input'];
  model?: InputMaybe<Scalars['String']['input']>;
  moduleId?: InputMaybe<Scalars['String']['input']>;
  projectId: Scalars['String']['input'];
  prompt: Scalars['String']['input'];
  provider?: InputMaybe<Scalars['String']['input']>;
};

export type AgentRunHolding = {
  __typename?: 'AgentRunHolding';
  agent?: Maybe<Scalars['String']['output']>;
  agent_run_id: Scalars['String']['output'];
  attention_reason?: Maybe<Scalars['String']['output']>;
  board_location?: Maybe<BoardRunLocation>;
  closed_at?: Maybe<Scalars['String']['output']>;
  effective_state: Scalars['String']['output'];
  host: Scalars['String']['output'];
  last_output_at?: Maybe<Scalars['String']['output']>;
  launch_model?: Maybe<Scalars['String']['output']>;
  launch_state?: Maybe<Scalars['String']['output']>;
  module_id: Scalars['String']['output'];
  output_sequence: Scalars['Int']['output'];
  outside_activity_at?: Maybe<Scalars['String']['output']>;
  project_id: Scalars['String']['output'];
  provider_session_id?: Maybe<Scalars['String']['output']>;
  scope: Scalars['String']['output'];
  stage_skill_availability?: Maybe<Scalars['String']['output']>;
  started_at: Scalars['String']['output'];
  state: Scalars['String']['output'];
  task_id?: Maybe<Scalars['String']['output']>;
  updated_at: Scalars['String']['output'];
  workflow_chat: Scalars['Boolean']['output'];
};

export type AgentRunUpdateInput = {
  acknowledgeOutsideActivity?: InputMaybe<Scalars['Boolean']['input']>;
  close?: InputMaybe<Scalars['Boolean']['input']>;
  conversationTitle?: InputMaybe<Scalars['String']['input']>;
  end?: InputMaybe<Scalars['Boolean']['input']>;
};

export type AgentRunViewerLeases = {
  __typename?: 'AgentRunViewerLeases';
  acquiredAt: Scalars['String']['output'];
  agentRun?: Maybe<AgentRuns>;
  agentRunId: Scalars['String']['output'];
  expiresAt: Scalars['String']['output'];
  generation: Scalars['String']['output'];
  transport: Scalars['String']['output'];
  viewerId: Scalars['String']['output'];
};

export type AgentRunViewerLeasesConnection = {
  __typename?: 'AgentRunViewerLeasesConnection';
  edges: Array<AgentRunViewerLeasesEdge>;
  nodes: Array<AgentRunViewerLeases>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type AgentRunViewerLeasesEdge = {
  __typename?: 'AgentRunViewerLeasesEdge';
  cursor: Scalars['String']['output'];
  node: AgentRunViewerLeases;
};

export type AgentRunViewerLeasesFilterInput = {
  acquiredAt?: InputMaybe<StringFilterInput>;
  agentRunId?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<AgentRunViewerLeasesFilterInput>>;
  expiresAt?: InputMaybe<StringFilterInput>;
  generation?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<AgentRunViewerLeasesFilterInput>;
  or?: InputMaybe<Array<AgentRunViewerLeasesFilterInput>>;
  transport?: InputMaybe<StringFilterInput>;
  viewerId?: InputMaybe<StringFilterInput>;
};

export type AgentRunViewerLeasesHavingInput = {
  agentRun?: InputMaybe<AgentRunsFilterInput>;
};

export type AgentRunViewerLeasesOrderInput = {
  acquiredAt?: InputMaybe<OrderByEnum>;
  agentRunId?: InputMaybe<OrderByEnum>;
  expiresAt?: InputMaybe<OrderByEnum>;
  generation?: InputMaybe<OrderByEnum>;
  transport?: InputMaybe<OrderByEnum>;
  viewerId?: InputMaybe<OrderByEnum>;
};

export type AgentRuns = {
  __typename?: 'AgentRuns';
  agent?: Maybe<Scalars['String']['output']>;
  closedAt?: Maybe<Scalars['String']['output']>;
  conversationTitle?: Maybe<Scalars['String']['output']>;
  endedAt?: Maybe<Scalars['String']['output']>;
  error?: Maybe<Scalars['String']['output']>;
  exitCode?: Maybe<Scalars['Int']['output']>;
  host: Scalars['String']['output'];
  id: Scalars['String']['output'];
  initialPrompt?: Maybe<Scalars['String']['output']>;
  issue?: Maybe<WorktrackerIssue>;
  issueId: Scalars['String']['output'];
  launchModel?: Maybe<Scalars['String']['output']>;
  launchReasoning?: Maybe<Scalars['String']['output']>;
  launchState?: Maybe<Scalars['String']['output']>;
  launchUnattended: Scalars['Boolean']['output'];
  lifecycleState?: Maybe<Scalars['String']['output']>;
  lifecycleUpdatedAt?: Maybe<Scalars['String']['output']>;
  providerSessionId?: Maybe<Scalars['String']['output']>;
  resumedFrom?: Maybe<Scalars['String']['output']>;
  scope: Scalars['String']['output'];
  stageSkillAvailability?: Maybe<Scalars['String']['output']>;
  startedAt: Scalars['String']['output'];
  status: Scalars['String']['output'];
  terminalSession: AgentTerminalSessionsConnection;
  ticketSeq?: Maybe<Scalars['Int']['output']>;
  workflowChat: Scalars['Boolean']['output'];
};


export type AgentRunsTerminalSessionArgs = {
  filters?: InputMaybe<AgentTerminalSessionsFilterInput>;
  orderBy?: InputMaybe<AgentTerminalSessionsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type AgentRunsConnection = {
  __typename?: 'AgentRunsConnection';
  edges: Array<AgentRunsEdge>;
  nodes: Array<AgentRuns>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type AgentRunsEdge = {
  __typename?: 'AgentRunsEdge';
  cursor: Scalars['String']['output'];
  node: AgentRuns;
};

export type AgentRunsFilterInput = {
  agent?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<AgentRunsFilterInput>>;
  closedAt?: InputMaybe<StringFilterInput>;
  conversationTitle?: InputMaybe<StringFilterInput>;
  endedAt?: InputMaybe<StringFilterInput>;
  error?: InputMaybe<StringFilterInput>;
  exitCode?: InputMaybe<IntegerFilterInput>;
  host?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  initialPrompt?: InputMaybe<StringFilterInput>;
  issueId?: InputMaybe<StringFilterInput>;
  launchModel?: InputMaybe<StringFilterInput>;
  launchReasoning?: InputMaybe<StringFilterInput>;
  launchState?: InputMaybe<StringFilterInput>;
  launchUnattended?: InputMaybe<BooleanFilterInput>;
  lifecycleState?: InputMaybe<StringFilterInput>;
  lifecycleUpdatedAt?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<AgentRunsFilterInput>;
  or?: InputMaybe<Array<AgentRunsFilterInput>>;
  providerSessionId?: InputMaybe<StringFilterInput>;
  resumedFrom?: InputMaybe<StringFilterInput>;
  scope?: InputMaybe<StringFilterInput>;
  stageSkillAvailability?: InputMaybe<StringFilterInput>;
  startedAt?: InputMaybe<StringFilterInput>;
  status?: InputMaybe<StringFilterInput>;
  ticketSeq?: InputMaybe<IntegerFilterInput>;
  workflowChat?: InputMaybe<BooleanFilterInput>;
};

export type AgentRunsHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
  terminalSession?: InputMaybe<AgentTerminalSessionsFilterInput>;
};

export type AgentRunsOrderInput = {
  agent?: InputMaybe<OrderByEnum>;
  closedAt?: InputMaybe<OrderByEnum>;
  conversationTitle?: InputMaybe<OrderByEnum>;
  endedAt?: InputMaybe<OrderByEnum>;
  error?: InputMaybe<OrderByEnum>;
  exitCode?: InputMaybe<OrderByEnum>;
  host?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  initialPrompt?: InputMaybe<OrderByEnum>;
  issueId?: InputMaybe<OrderByEnum>;
  launchModel?: InputMaybe<OrderByEnum>;
  launchReasoning?: InputMaybe<OrderByEnum>;
  launchState?: InputMaybe<OrderByEnum>;
  launchUnattended?: InputMaybe<OrderByEnum>;
  lifecycleState?: InputMaybe<OrderByEnum>;
  lifecycleUpdatedAt?: InputMaybe<OrderByEnum>;
  providerSessionId?: InputMaybe<OrderByEnum>;
  resumedFrom?: InputMaybe<OrderByEnum>;
  scope?: InputMaybe<OrderByEnum>;
  stageSkillAvailability?: InputMaybe<OrderByEnum>;
  startedAt?: InputMaybe<OrderByEnum>;
  status?: InputMaybe<OrderByEnum>;
  ticketSeq?: InputMaybe<OrderByEnum>;
  workflowChat?: InputMaybe<OrderByEnum>;
};

export type AgentTerminalSessions = {
  __typename?: 'AgentTerminalSessions';
  agent?: Maybe<Scalars['String']['output']>;
  agentRun?: Maybe<AgentRuns>;
  agentRunId: Scalars['String']['output'];
  createdAt: Scalars['String']['output'];
  docRelPath?: Maybe<Scalars['String']['output']>;
  moduleId: Scalars['String']['output'];
  projectId: Scalars['String']['output'];
  scope: Scalars['String']['output'];
  taskId: Scalars['String']['output'];
  terminatedAt?: Maybe<Scalars['String']['output']>;
};

export type AgentTerminalSessionsConnection = {
  __typename?: 'AgentTerminalSessionsConnection';
  edges: Array<AgentTerminalSessionsEdge>;
  nodes: Array<AgentTerminalSessions>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type AgentTerminalSessionsEdge = {
  __typename?: 'AgentTerminalSessionsEdge';
  cursor: Scalars['String']['output'];
  node: AgentTerminalSessions;
};

export type AgentTerminalSessionsFilterInput = {
  agent?: InputMaybe<StringFilterInput>;
  agentRunId?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<AgentTerminalSessionsFilterInput>>;
  createdAt?: InputMaybe<StringFilterInput>;
  docRelPath?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<AgentTerminalSessionsFilterInput>;
  or?: InputMaybe<Array<AgentTerminalSessionsFilterInput>>;
  projectId?: InputMaybe<StringFilterInput>;
  scope?: InputMaybe<StringFilterInput>;
  taskId?: InputMaybe<StringFilterInput>;
  terminatedAt?: InputMaybe<StringFilterInput>;
};

export type AgentTerminalSessionsHavingInput = {
  agentRun?: InputMaybe<AgentRunsFilterInput>;
};

export type AgentTerminalSessionsOrderInput = {
  agent?: InputMaybe<OrderByEnum>;
  agentRunId?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  docRelPath?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  scope?: InputMaybe<OrderByEnum>;
  taskId?: InputMaybe<OrderByEnum>;
  terminatedAt?: InputMaybe<OrderByEnum>;
};

export type AutomationAttemptProjection = {
  __typename?: 'AutomationAttemptProjection';
  agent_run_id?: Maybe<Scalars['String']['output']>;
  attempt_id: Scalars['String']['output'];
  delivery_mode?: Maybe<Scalars['String']['output']>;
  error?: Maybe<Scalars['String']['output']>;
  failure?: Maybe<Scalars['Json']['output']>;
  retry_of_attempt_id?: Maybe<Scalars['String']['output']>;
  retryable: Scalars['Boolean']['output'];
  root_attempt_id: Scalars['String']['output'];
  status: Scalars['String']['output'];
  updated_at: Scalars['String']['output'];
  work_item_id: Scalars['String']['output'];
};

export type BoardMacs = {
  __typename?: 'BoardMacs';
  id: Scalars['String']['output'];
  name: Scalars['String']['output'];
  person?: Maybe<BoardPeople>;
  personId: Scalars['String']['output'];
};

export type BoardMacsConnection = {
  __typename?: 'BoardMacsConnection';
  edges: Array<BoardMacsEdge>;
  nodes: Array<BoardMacs>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type BoardMacsEdge = {
  __typename?: 'BoardMacsEdge';
  cursor: Scalars['String']['output'];
  node: BoardMacs;
};

export type BoardMacsFilterInput = {
  and?: InputMaybe<Array<BoardMacsFilterInput>>;
  id?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<BoardMacsFilterInput>;
  or?: InputMaybe<Array<BoardMacsFilterInput>>;
  personId?: InputMaybe<StringFilterInput>;
};

export type BoardMacsHavingInput = {
  person?: InputMaybe<BoardPeopleFilterInput>;
};

export type BoardMacsOrderInput = {
  id?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  personId?: InputMaybe<OrderByEnum>;
};

export type BoardModuleFolderPresence = {
  __typename?: 'BoardModuleFolderPresence';
  available: Scalars['Boolean']['output'];
  boardMacId: Scalars['String']['output'];
  moduleId: Scalars['String']['output'];
  repositoryAddress?: Maybe<Scalars['String']['output']>;
};

export type BoardModuleFolderPresenceConnection = {
  __typename?: 'BoardModuleFolderPresenceConnection';
  edges: Array<BoardModuleFolderPresenceEdge>;
  nodes: Array<BoardModuleFolderPresence>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type BoardModuleFolderPresenceEdge = {
  __typename?: 'BoardModuleFolderPresenceEdge';
  cursor: Scalars['String']['output'];
  node: BoardModuleFolderPresence;
};

export type BoardModuleFolderPresenceFilterInput = {
  and?: InputMaybe<Array<BoardModuleFolderPresenceFilterInput>>;
  available?: InputMaybe<BooleanFilterInput>;
  boardMacId?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<BoardModuleFolderPresenceFilterInput>;
  or?: InputMaybe<Array<BoardModuleFolderPresenceFilterInput>>;
  repositoryAddress?: InputMaybe<StringFilterInput>;
};

export type BoardModuleFolderPresenceHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type BoardModuleFolderPresenceOrderInput = {
  available?: InputMaybe<OrderByEnum>;
  boardMacId?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  repositoryAddress?: InputMaybe<OrderByEnum>;
};

export type BoardPeople = {
  __typename?: 'BoardPeople';
  id: Scalars['String']['output'];
  name: Scalars['String']['output'];
};

export type BoardPeopleConnection = {
  __typename?: 'BoardPeopleConnection';
  edges: Array<BoardPeopleEdge>;
  nodes: Array<BoardPeople>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type BoardPeopleEdge = {
  __typename?: 'BoardPeopleEdge';
  cursor: Scalars['String']['output'];
  node: BoardPeople;
};

export type BoardPeopleFilterInput = {
  and?: InputMaybe<Array<BoardPeopleFilterInput>>;
  id?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<BoardPeopleFilterInput>;
  or?: InputMaybe<Array<BoardPeopleFilterInput>>;
};

export type BoardPeopleHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type BoardPeopleOrderInput = {
  id?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
};

export type BoardRunLocation = {
  __typename?: 'BoardRunLocation';
  last_known: Scalars['Boolean']['output'];
  mac_id: Scalars['String']['output'];
  mac_name: Scalars['String']['output'];
  person_id?: Maybe<Scalars['String']['output']>;
  person_name?: Maybe<Scalars['String']['output']>;
  remote: Scalars['Boolean']['output'];
  source_run_id: Scalars['String']['output'];
  t3_environment_id?: Maybe<Scalars['String']['output']>;
  t3_thread_id?: Maybe<Scalars['String']['output']>;
};

export type BoardWorktreePresence = {
  __typename?: 'BoardWorktreePresence';
  available: Scalars['Boolean']['output'];
  boardMacId: Scalars['String']['output'];
  branch?: Maybe<Scalars['String']['output']>;
  headCommit?: Maybe<Scalars['String']['output']>;
  moduleId?: Maybe<Scalars['String']['output']>;
  origin?: Maybe<Scalars['String']['output']>;
  taskId: Scalars['String']['output'];
  worktreeId: Scalars['String']['output'];
};

export type BoardWorktreePresenceConnection = {
  __typename?: 'BoardWorktreePresenceConnection';
  edges: Array<BoardWorktreePresenceEdge>;
  nodes: Array<BoardWorktreePresence>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type BoardWorktreePresenceEdge = {
  __typename?: 'BoardWorktreePresenceEdge';
  cursor: Scalars['String']['output'];
  node: BoardWorktreePresence;
};

export type BoardWorktreePresenceFilterInput = {
  and?: InputMaybe<Array<BoardWorktreePresenceFilterInput>>;
  available?: InputMaybe<BooleanFilterInput>;
  boardMacId?: InputMaybe<StringFilterInput>;
  branch?: InputMaybe<StringFilterInput>;
  headCommit?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<BoardWorktreePresenceFilterInput>;
  or?: InputMaybe<Array<BoardWorktreePresenceFilterInput>>;
  origin?: InputMaybe<StringFilterInput>;
  taskId?: InputMaybe<StringFilterInput>;
  worktreeId?: InputMaybe<StringFilterInput>;
};

export type BoardWorktreePresenceHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type BoardWorktreePresenceOrderInput = {
  available?: InputMaybe<OrderByEnum>;
  boardMacId?: InputMaybe<OrderByEnum>;
  branch?: InputMaybe<OrderByEnum>;
  headCommit?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  origin?: InputMaybe<OrderByEnum>;
  taskId?: InputMaybe<OrderByEnum>;
  worktreeId?: InputMaybe<OrderByEnum>;
};

export type BooleanFilterInput = {
  eq?: InputMaybe<Scalars['Boolean']['input']>;
  gt?: InputMaybe<Scalars['Boolean']['input']>;
  gte?: InputMaybe<Scalars['Boolean']['input']>;
  is_in?: InputMaybe<Array<Scalars['Boolean']['input']>>;
  is_not_in?: InputMaybe<Array<Scalars['Boolean']['input']>>;
  is_null?: InputMaybe<Scalars['Boolean']['input']>;
  lt?: InputMaybe<Scalars['Boolean']['input']>;
  lte?: InputMaybe<Scalars['Boolean']['input']>;
  ne?: InputMaybe<Scalars['Boolean']['input']>;
};

export type ChangedFile = {
  __typename?: 'ChangedFile';
  binary: Scalars['Boolean']['output'];
  deletions?: Maybe<Scalars['Int']['output']>;
  insertions?: Maybe<Scalars['Int']['output']>;
  path: Scalars['String']['output'];
  previous_path?: Maybe<Scalars['String']['output']>;
  status: Scalars['String']['output'];
};

export type CurrentWorktreeView = {
  __typename?: 'CurrentWorktreeView';
  available: Scalars['Boolean']['output'];
  branch?: Maybe<Scalars['String']['output']>;
  clean?: Maybe<Scalars['Boolean']['output']>;
  dirty?: Maybe<Scalars['Boolean']['output']>;
  kind: Scalars['String']['output'];
  pull_request: PullRequestStatusView;
  pull_request_state: Scalars['String']['output'];
  reason?: Maybe<Scalars['String']['output']>;
  task_id?: Maybe<Scalars['String']['output']>;
  task_key?: Maybe<Scalars['String']['output']>;
  task_name?: Maybe<Scalars['String']['output']>;
  unpushed_count?: Maybe<Scalars['Int']['output']>;
};

export type CursorInput = {
  cursor?: InputMaybe<Scalars['String']['input']>;
  limit: Scalars['Int']['input'];
};

export type DesignDocuments = {
  __typename?: 'DesignDocuments';
  contentDigest?: Maybe<Scalars['String']['output']>;
  createdAt: Scalars['String']['output'];
  id: Scalars['String']['output'];
  moduleId: Scalars['String']['output'];
  relPath: Scalars['String']['output'];
  scope: Scalars['String']['output'];
  taskId: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
};

export type DesignDocumentsConnection = {
  __typename?: 'DesignDocumentsConnection';
  edges: Array<DesignDocumentsEdge>;
  nodes: Array<DesignDocuments>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type DesignDocumentsEdge = {
  __typename?: 'DesignDocumentsEdge';
  cursor: Scalars['String']['output'];
  node: DesignDocuments;
};

export type DesignDocumentsFilterInput = {
  and?: InputMaybe<Array<DesignDocumentsFilterInput>>;
  contentDigest?: InputMaybe<StringFilterInput>;
  createdAt?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<DesignDocumentsFilterInput>;
  or?: InputMaybe<Array<DesignDocumentsFilterInput>>;
  relPath?: InputMaybe<StringFilterInput>;
  scope?: InputMaybe<StringFilterInput>;
  taskId?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<StringFilterInput>;
};

export type DesignDocumentsHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type DesignDocumentsOrderInput = {
  contentDigest?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  relPath?: InputMaybe<OrderByEnum>;
  scope?: InputMaybe<OrderByEnum>;
  taskId?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type DocumentSaveOutcome = {
  __typename?: 'DocumentSaveOutcome';
  digest: Scalars['String']['output'];
  document_id: Scalars['String']['output'];
  saved: Scalars['Boolean']['output'];
  stale: Scalars['Boolean']['output'];
};

export type FileDiffView = {
  __typename?: 'FileDiffView';
  binary: Scalars['Boolean']['output'];
  patch: Scalars['String']['output'];
  path: Scalars['String']['output'];
  status: Scalars['String']['output'];
  truncated: Scalars['Boolean']['output'];
};

export type FloatFilterInput = {
  between?: InputMaybe<Array<Scalars['Float']['input']>>;
  eq?: InputMaybe<Scalars['Float']['input']>;
  gt?: InputMaybe<Scalars['Float']['input']>;
  gte?: InputMaybe<Scalars['Float']['input']>;
  is_in?: InputMaybe<Array<Scalars['Float']['input']>>;
  is_not_in?: InputMaybe<Array<Scalars['Float']['input']>>;
  is_null?: InputMaybe<Scalars['Boolean']['input']>;
  lt?: InputMaybe<Scalars['Float']['input']>;
  lte?: InputMaybe<Scalars['Float']['input']>;
  ne?: InputMaybe<Scalars['Float']['input']>;
  not_between?: InputMaybe<Array<Scalars['Float']['input']>>;
};

export type GlobalLaunchDefault = {
  __typename?: 'GlobalLaunchDefault';
  model?: Maybe<Scalars['String']['output']>;
  profile?: Maybe<Scalars['String']['output']>;
  provider: Scalars['String']['output'];
  reasoning?: Maybe<Scalars['String']['output']>;
};

export type GraphRunDeletePayload = {
  __typename?: 'GraphRunDeletePayload';
  cleared_child_ids: Array<Scalars['String']['output']>;
  graph_run: GraphRuns;
};

export type GraphRunMutationPayload = {
  __typename?: 'GraphRunMutationPayload';
  dirty_base_task_ids: Array<Scalars['String']['output']>;
  graph_run: GraphRuns;
  prepared_child_ids: Array<Scalars['String']['output']>;
};

export type GraphRuns = {
  __typename?: 'GraphRuns';
  agent?: Maybe<Scalars['String']['output']>;
  createdAt: Scalars['String']['output'];
  executionMode: Scalars['String']['output'];
  module?: Maybe<WorktrackerIssue>;
  moduleId?: Maybe<Scalars['String']['output']>;
  project?: Maybe<WorktrackerProject>;
  projectId: Scalars['String']['output'];
  root?: Maybe<WorktrackerIssue>;
  rootId: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
};

export type GraphRunsConnection = {
  __typename?: 'GraphRunsConnection';
  edges: Array<GraphRunsEdge>;
  nodes: Array<GraphRuns>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type GraphRunsEdge = {
  __typename?: 'GraphRunsEdge';
  cursor: Scalars['String']['output'];
  node: GraphRuns;
};

export type GraphRunsFilterInput = {
  agent?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<GraphRunsFilterInput>>;
  createdAt?: InputMaybe<TextFilterInput>;
  executionMode?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<GraphRunsFilterInput>;
  or?: InputMaybe<Array<GraphRunsFilterInput>>;
  projectId?: InputMaybe<StringFilterInput>;
  rootId?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type GraphRunsHavingInput = {
  module?: InputMaybe<WorktrackerIssueFilterInput>;
  project?: InputMaybe<WorktrackerProjectFilterInput>;
  root?: InputMaybe<WorktrackerIssueFilterInput>;
};

export type GraphRunsOrderInput = {
  agent?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  executionMode?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  rootId?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type IdentityFilterInput = {
  between?: InputMaybe<Array<Scalars['String']['input']>>;
  eq?: InputMaybe<Scalars['String']['input']>;
  gt?: InputMaybe<Scalars['String']['input']>;
  gte?: InputMaybe<Scalars['String']['input']>;
  is_in?: InputMaybe<Array<Scalars['String']['input']>>;
  is_not_in?: InputMaybe<Array<Scalars['String']['input']>>;
  is_null?: InputMaybe<Scalars['Boolean']['input']>;
  lt?: InputMaybe<Scalars['String']['input']>;
  lte?: InputMaybe<Scalars['String']['input']>;
  ne?: InputMaybe<Scalars['String']['input']>;
  not_between?: InputMaybe<Array<Scalars['String']['input']>>;
};

export type InstantRunTicket = {
  __typename?: 'InstantRunTicket';
  agent?: Maybe<Scalars['String']['output']>;
  agent_run_id: Scalars['String']['output'];
  closed_at?: Maybe<Scalars['String']['output']>;
  end_kind?: Maybe<Scalars['String']['output']>;
  ended_at?: Maybe<Scalars['String']['output']>;
  host: Scalars['String']['output'];
  module_id: Scalars['String']['output'];
  outside_activity_at?: Maybe<Scalars['String']['output']>;
  started_at: Scalars['String']['output'];
  t3_thread_id?: Maybe<Scalars['String']['output']>;
  title: Scalars['String']['output'];
  user_title?: Maybe<Scalars['String']['output']>;
};

export type IntegerFilterInput = {
  between?: InputMaybe<Array<Scalars['Int']['input']>>;
  eq?: InputMaybe<Scalars['Int']['input']>;
  gt?: InputMaybe<Scalars['Int']['input']>;
  gte?: InputMaybe<Scalars['Int']['input']>;
  is_in?: InputMaybe<Array<Scalars['Int']['input']>>;
  is_not_in?: InputMaybe<Array<Scalars['Int']['input']>>;
  is_null?: InputMaybe<Scalars['Boolean']['input']>;
  lt?: InputMaybe<Scalars['Int']['input']>;
  lte?: InputMaybe<Scalars['Int']['input']>;
  ne?: InputMaybe<Scalars['Int']['input']>;
  not_between?: InputMaybe<Array<Scalars['Int']['input']>>;
};

export type JsonFilterInput = {
  eq?: InputMaybe<Scalars['Json']['input']>;
  ne?: InputMaybe<Scalars['Json']['input']>;
};

export type KeybindingSetting = {
  __typename?: 'KeybindingSetting';
  key: Scalars['String']['output'];
  scope: Scalars['String']['output'];
  updated_at: Scalars['String']['output'];
  value: Scalars['Json']['output'];
};

export type LaunchSkillAvailabilityEntry = {
  __typename?: 'LaunchSkillAvailabilityEntry';
  installed_name?: Maybe<Scalars['String']['output']>;
  location?: Maybe<Scalars['String']['output']>;
  reason?: Maybe<Scalars['String']['output']>;
  requested: Scalars['String']['output'];
  status: Scalars['String']['output'];
};

export type LaunchSkillAvailabilityPayload = {
  __typename?: 'LaunchSkillAvailabilityPayload';
  code?: Maybe<Scalars['String']['output']>;
  message?: Maybe<Scalars['String']['output']>;
  provider?: Maybe<Scalars['String']['output']>;
  searched_roots: Array<Scalars['String']['output']>;
  skills: Array<LaunchSkillAvailabilityEntry>;
  status: Scalars['String']['output'];
};

export type LifecycleAccepted = {
  __typename?: 'LifecycleAccepted';
  accepted: Scalars['Boolean']['output'];
  applied: Scalars['Boolean']['output'];
  event_cursor?: Maybe<Scalars['Int']['output']>;
  known_run: Scalars['Boolean']['output'];
  occurred_at: Scalars['String']['output'];
  state?: Maybe<Scalars['String']['output']>;
};

export type LocalMergeDestinationView = {
  __typename?: 'LocalMergeDestinationView';
  branch: Scalars['String']['output'];
  checkout?: Maybe<Scalars['String']['output']>;
};

export type MergePreparationResult = {
  __typename?: 'MergePreparationResult';
  agent: Scalars['String']['output'];
  agent_run_id: Scalars['String']['output'];
  branch: Scalars['String']['output'];
  operation_id: Scalars['String']['output'];
  pull_request_url: Scalars['String']['output'];
  top_level_task_id: Scalars['String']['output'];
};

export type MigrationProbes = {
  __typename?: 'MigrationProbes';
  id: Scalars['Int']['output'];
  value: Scalars['String']['output'];
};

export type MigrationProbesBasic = {
  __typename?: 'MigrationProbesBasic';
  id: Scalars['Int']['output'];
  value: Scalars['String']['output'];
};

export type MigrationProbesConnection = {
  __typename?: 'MigrationProbesConnection';
  edges: Array<MigrationProbesEdge>;
  nodes: Array<MigrationProbes>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type MigrationProbesEdge = {
  __typename?: 'MigrationProbesEdge';
  cursor: Scalars['String']['output'];
  node: MigrationProbes;
};

export type MigrationProbesFilterInput = {
  and?: InputMaybe<Array<MigrationProbesFilterInput>>;
  id?: InputMaybe<IntegerFilterInput>;
  not?: InputMaybe<MigrationProbesFilterInput>;
  or?: InputMaybe<Array<MigrationProbesFilterInput>>;
  value?: InputMaybe<StringFilterInput>;
};

export type MigrationProbesHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type MigrationProbesInsertInput = {
  id: Scalars['Int']['input'];
  value: Scalars['String']['input'];
};

export type MigrationProbesOrderInput = {
  id?: InputMaybe<OrderByEnum>;
  value?: InputMaybe<OrderByEnum>;
};

export type ModuleCheckoutChangesView = {
  __typename?: 'ModuleCheckoutChangesView';
  available: Scalars['Boolean']['output'];
  baseline?: Maybe<Scalars['String']['output']>;
  baseline_kind?: Maybe<Scalars['String']['output']>;
  branch?: Maybe<Scalars['String']['output']>;
  clean?: Maybe<Scalars['Boolean']['output']>;
  committed_count: Scalars['Int']['output'];
  default_branch?: Maybe<Scalars['String']['output']>;
  deletions: Scalars['Int']['output'];
  dirty?: Maybe<Scalars['Boolean']['output']>;
  files: Array<ChangedFile>;
  insertions: Scalars['Int']['output'];
  pull_request_creation_eligible: Scalars['Boolean']['output'];
  reason?: Maybe<Scalars['String']['output']>;
  truncated: Scalars['Boolean']['output'];
  unpushed_count?: Maybe<Scalars['Int']['output']>;
};

export type ModuleLinkPathInput = {
  path: Scalars['String']['input'];
};

export type ModuleLinks = {
  __typename?: 'ModuleLinks';
  createdAt: Scalars['String']['output'];
  id: Scalars['String']['output'];
  issue?: Maybe<WorktrackerIssue>;
  moduleId: Scalars['String']['output'];
  path: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
};

export type ModuleLinksConnection = {
  __typename?: 'ModuleLinksConnection';
  edges: Array<ModuleLinksEdge>;
  nodes: Array<ModuleLinks>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type ModuleLinksEdge = {
  __typename?: 'ModuleLinksEdge';
  cursor: Scalars['String']['output'];
  node: ModuleLinks;
};

export type ModuleLinksFilterInput = {
  and?: InputMaybe<Array<ModuleLinksFilterInput>>;
  createdAt?: InputMaybe<TextFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<ModuleLinksFilterInput>;
  or?: InputMaybe<Array<ModuleLinksFilterInput>>;
  path?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type ModuleLinksHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
};

export type ModuleLinksOrderInput = {
  createdAt?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  path?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type ModuleVersionControlView = {
  __typename?: 'ModuleVersionControlView';
  checkout: ModuleCheckoutChangesView;
  module_id: Scalars['String']['output'];
  worktrees: Array<CurrentWorktreeView>;
  worktrees_truncated: Scalars['Boolean']['output'];
};

export type Mutation = {
  __typename?: 'Mutation';
  acknowledge_onboarding: WorktrackerProject;
  agent_execution_create: AgentExecutions;
  agent_execution_update: AgentExecutions;
  agent_run_create: AgentRuns;
  clear_module_link: Scalars['Boolean']['output'];
  create_issue_type_transition: WorktrackerIssuetypetransition;
  create_project: WorktrackerProject;
  create_sprint_goal: WorktrackerSprintGoal;
  create_state: WorktrackerState;
  create_viewer_lease: AgentRunViewerLeases;
  create_work_item: WorktrackerIssue;
  delete_attachment: Scalars['Boolean']['output'];
  delete_issue_type: Scalars['Boolean']['output'];
  delete_issue_type_transition: Scalars['Boolean']['output'];
  delete_project: Scalars['Boolean']['output'];
  delete_sprint_goal: Scalars['Boolean']['output'];
  delete_state: Scalars['Boolean']['output'];
  delete_viewer_lease?: Maybe<AgentRunViewerLeases>;
  delete_work_item: Scalars['Boolean']['output'];
  dismiss_automation_attempt: AutomationAttemptProjection;
  graph_run_create: GraphRunMutationPayload;
  graph_run_delete: GraphRunDeletePayload;
  graph_run_update: GraphRunMutationPayload;
  ingest_agent_lifecycle: LifecycleAccepted;
  leave_shared_board: Scalars['Boolean']['output'];
  migrationProbesCreateOne: MigrationProbesBasic;
  module_checkout_commit: RepositoryCommandResult;
  module_checkout_commit_push: RepositoryCommandResult;
  module_checkout_pull_request_create: PullRequestCreationResult;
  module_checkout_push: RepositoryCommandResult;
  refresh_scratch_document_registry: Array<DesignDocuments>;
  refresh_task_document_registry: Array<DesignDocuments>;
  remove_board_mac: Scalars['Boolean']['output'];
  remove_state_from_issue_type_workflow: Scalars['Boolean']['output'];
  reorder_issue_types: Array<WorktrackerIssuetype>;
  reorder_module_presentation: WorktrackerModulepresentation;
  reorder_sprint: WorktrackerSprint;
  reorder_sprint_goals: Array<WorktrackerSprintGoal>;
  reorder_states: Array<WorktrackerState>;
  reorder_work_item: WorktrackerIssue;
  retry_automation_attempt: AutomationAttemptProjection;
  run_now: RunNowPayload;
  save_design_document: DocumentSaveOutcome;
  set_module_link: ModuleLinks;
  terminal_output_observe: TerminalOutputObservation;
  terminal_session_create: AgentTerminalSessions;
  terminal_session_update: AgentTerminalSessions;
  update_agent_run: AgentRuns;
  update_background_setting: KeybindingSetting;
  update_global_mcp_setup_setting: KeybindingSetting;
  update_instant_launch_setting: KeybindingSetting;
  update_issue_type: WorktrackerIssuetype;
  update_issue_type_transition: WorktrackerIssuetypetransition;
  update_keybinding_setting: KeybindingSetting;
  update_launch_choice_setting: KeybindingSetting;
  update_module_presentation: WorktrackerModulepresentation;
  update_person: BoardPeople;
  update_project: WorktrackerProject;
  update_provider_catalog: ProviderCatalog;
  update_remote_launch_setting: KeybindingSetting;
  update_resume_point_setting: KeybindingSetting;
  update_sprint: WorktrackerSprint;
  update_sprint_goal: WorktrackerSprintGoal;
  update_sprint_suggestion: WorktrackerSprintSuggestion;
  update_state: WorktrackerState;
  update_viewer_lease: AgentRunViewerLeases;
  update_work_item: WorktrackerIssue;
  upsert_issue_type_launch_binding: WorktrackerLaunchbinding;
  worktrackerIssuetypeCreateOne: WorktrackerIssuetypeBasic;
  worktrackerSprintCreateOne: WorktrackerSprint;
  worktree_cleanup: WorktreeDiscardResult;
  worktree_commit: RepositoryCommandResult;
  worktree_commit_push: RepositoryCommandResult;
  worktree_create: WorktreeStatusView;
  worktree_discard: WorktreeDiscardResult;
  worktree_merge: WorktreeMergeResult;
  worktree_merge_abort: WorktreeMergeResult;
  worktree_merge_finish: WorktreeMergeResult;
  worktree_pull_request_create: PullRequestCreationResult;
  worktree_pull_request_follow_up: PullRequestCreationResult;
  worktree_pull_request_merge_prepare: MergePreparationResult;
  worktree_pull_request_replace: PullRequestCreationResult;
  worktree_push: RepositoryCommandResult;
};


export type MutationAcknowledge_OnboardingArgs = {
  project_id: Scalars['String']['input'];
};


export type MutationAgent_Execution_CreateArgs = {
  client_request_id: Scalars['String']['input'];
  project_id: Scalars['String']['input'];
  sprint_id: Scalars['String']['input'];
};


export type MutationAgent_Execution_UpdateArgs = {
  cancel_requested: Scalars['Boolean']['input'];
  id: Scalars['String']['input'];
  project_id: Scalars['String']['input'];
};


export type MutationAgent_Run_CreateArgs = {
  input: AgentRunCreateInput;
};


export type MutationClear_Module_LinkArgs = {
  module_id: Scalars['String']['input'];
};


export type MutationCreate_Issue_Type_TransitionArgs = {
  agent_allowed: Scalars['Boolean']['input'];
  from_state_id: Scalars['String']['input'];
  handoff: Scalars['Boolean']['input'];
  issue_type_id: Scalars['String']['input'];
  to_state_id: Scalars['String']['input'];
  workflow_revision: Scalars['Int']['input'];
};


export type MutationCreate_ProjectArgs = {
  description?: InputMaybe<Scalars['String']['input']>;
  name: Scalars['String']['input'];
  slug: Scalars['String']['input'];
};


export type MutationCreate_Sprint_GoalArgs = {
  sprint_id: Scalars['String']['input'];
  text: Scalars['String']['input'];
};


export type MutationCreate_StateArgs = {
  color?: InputMaybe<Scalars['String']['input']>;
  group: Scalars['String']['input'];
  name: Scalars['String']['input'];
  project_id: Scalars['String']['input'];
};


export type MutationCreate_Viewer_LeaseArgs = {
  agent_run_id: Scalars['String']['input'];
  transport: Scalars['String']['input'];
  viewer_id: Scalars['String']['input'];
};


export type MutationCreate_Work_ItemArgs = {
  description?: InputMaybe<Scalars['String']['input']>;
  issue_type_id: Scalars['String']['input'];
  name: Scalars['String']['input'];
  parent_id?: InputMaybe<Scalars['String']['input']>;
  project_id: Scalars['String']['input'];
  sprint_id?: InputMaybe<Scalars['String']['input']>;
  state_id?: InputMaybe<Scalars['String']['input']>;
};


export type MutationDelete_AttachmentArgs = {
  id: Scalars['String']['input'];
};


export type MutationDelete_Issue_TypeArgs = {
  id: Scalars['String']['input'];
  reassign_to?: InputMaybe<Scalars['String']['input']>;
};


export type MutationDelete_Issue_Type_TransitionArgs = {
  from_state_id: Scalars['String']['input'];
  issue_type_id: Scalars['String']['input'];
  to_state_id: Scalars['String']['input'];
  workflow_revision: Scalars['Int']['input'];
};


export type MutationDelete_ProjectArgs = {
  id: Scalars['String']['input'];
};


export type MutationDelete_Sprint_GoalArgs = {
  id: Scalars['String']['input'];
};


export type MutationDelete_StateArgs = {
  state_id: Scalars['String']['input'];
};


export type MutationDelete_Viewer_LeaseArgs = {
  agent_run_id: Scalars['String']['input'];
  generation: Scalars['String']['input'];
  viewer_id: Scalars['String']['input'];
};


export type MutationDelete_Work_ItemArgs = {
  id: Scalars['String']['input'];
};


export type MutationDismiss_Automation_AttemptArgs = {
  attempt_id: Scalars['String']['input'];
};


export type MutationGraph_Run_CreateArgs = {
  execution_mode?: InputMaybe<Scalars['String']['input']>;
  root_id: Scalars['String']['input'];
};


export type MutationGraph_Run_DeleteArgs = {
  root_id: Scalars['String']['input'];
};


export type MutationGraph_Run_UpdateArgs = {
  execution_mode?: InputMaybe<Scalars['String']['input']>;
  root_id: Scalars['String']['input'];
};


export type MutationIngest_Agent_LifecycleArgs = {
  agent_run_id: Scalars['String']['input'];
  kind: Scalars['String']['input'];
  occurred_at: Scalars['String']['input'];
  provider_session_id?: InputMaybe<Scalars['String']['input']>;
};


export type MutationMigrationProbesCreateOneArgs = {
  data: MigrationProbesInsertInput;
};


export type MutationModule_Checkout_CommitArgs = {
  module_id: Scalars['String']['input'];
  operation_id: Scalars['String']['input'];
};


export type MutationModule_Checkout_Commit_PushArgs = {
  module_id: Scalars['String']['input'];
  operation_id: Scalars['String']['input'];
};


export type MutationModule_Checkout_Pull_Request_CreateArgs = {
  module_id: Scalars['String']['input'];
  operation_id: Scalars['String']['input'];
};


export type MutationModule_Checkout_PushArgs = {
  module_id: Scalars['String']['input'];
  operation_id: Scalars['String']['input'];
};


export type MutationRefresh_Scratch_Document_RegistryArgs = {
  module_id: Scalars['String']['input'];
};


export type MutationRefresh_Task_Document_RegistryArgs = {
  module_id?: InputMaybe<Scalars['String']['input']>;
  project_id?: InputMaybe<Scalars['String']['input']>;
  task_id: Scalars['String']['input'];
};


export type MutationRemove_Board_MacArgs = {
  mac_id: Scalars['String']['input'];
};


export type MutationRemove_State_From_Issue_Type_WorkflowArgs = {
  issue_type_id: Scalars['String']['input'];
  state_id: Scalars['String']['input'];
  workflow_revision: Scalars['Int']['input'];
};


export type MutationReorder_Issue_TypesArgs = {
  ordered_ids: Array<Scalars['String']['input']>;
  project_id: Scalars['String']['input'];
};


export type MutationReorder_Module_PresentationArgs = {
  after_id?: InputMaybe<Scalars['String']['input']>;
  before_id?: InputMaybe<Scalars['String']['input']>;
  initial_order_ids?: InputMaybe<Array<Scalars['String']['input']>>;
  module_id: Scalars['String']['input'];
};


export type MutationReorder_SprintArgs = {
  after_id?: InputMaybe<Scalars['String']['input']>;
  before_id?: InputMaybe<Scalars['String']['input']>;
  sprint_id: Scalars['String']['input'];
};


export type MutationReorder_Sprint_GoalsArgs = {
  ordered_ids: Array<Scalars['String']['input']>;
  sprint_id: Scalars['String']['input'];
};


export type MutationReorder_StatesArgs = {
  ordered_ids: Array<Scalars['String']['input']>;
  project_id: Scalars['String']['input'];
};


export type MutationReorder_Work_ItemArgs = {
  after_id?: InputMaybe<Scalars['String']['input']>;
  before_id?: InputMaybe<Scalars['String']['input']>;
  id: Scalars['String']['input'];
  initial_order_ids?: InputMaybe<Array<Scalars['String']['input']>>;
};


export type MutationRetry_Automation_AttemptArgs = {
  attempt_id: Scalars['String']['input'];
};


export type MutationRun_NowArgs = {
  chat_environment_id?: InputMaybe<Scalars['String']['input']>;
  host?: InputMaybe<Scalars['String']['input']>;
  id_or_key: Scalars['String']['input'];
  request_identity: Scalars['String']['input'];
};


export type MutationSave_Design_DocumentArgs = {
  content: Scalars['String']['input'];
  document_id: Scalars['String']['input'];
  expected_digest: Scalars['String']['input'];
  operation_id: Scalars['String']['input'];
};


export type MutationSet_Module_LinkArgs = {
  link: ModuleLinkPathInput;
  module_id: Scalars['String']['input'];
};


export type MutationTerminal_Output_ObserveArgs = {
  agent_run_id: Scalars['String']['input'];
};


export type MutationTerminal_Session_CreateArgs = {
  automation_attempt_id?: InputMaybe<Scalars['String']['input']>;
  client_request_id: Scalars['String']['input'];
  columns: Scalars['Int']['input'];
  design_directory_identity?: InputMaybe<Scalars['String']['input']>;
  document_relative_path?: InputMaybe<Scalars['String']['input']>;
  issue_id?: InputMaybe<Scalars['String']['input']>;
  kind: Scalars['String']['input'];
  model?: InputMaybe<Scalars['String']['input']>;
  module_id: Scalars['String']['input'];
  policy_reference?: InputMaybe<Scalars['String']['input']>;
  project_id?: InputMaybe<Scalars['String']['input']>;
  prompt?: InputMaybe<Scalars['String']['input']>;
  provider?: InputMaybe<Scalars['String']['input']>;
  reasoning?: InputMaybe<Scalars['String']['input']>;
  required_skills?: InputMaybe<Array<Scalars['String']['input']>>;
  resume_from_agent_run_id?: InputMaybe<Scalars['String']['input']>;
  rows: Scalars['Int']['input'];
  target_id?: InputMaybe<Scalars['String']['input']>;
  working_directory_identity?: InputMaybe<Scalars['String']['input']>;
};


export type MutationTerminal_Session_UpdateArgs = {
  agent_run_id: Scalars['String']['input'];
  termination_request_id?: InputMaybe<Scalars['String']['input']>;
};


export type MutationUpdate_Agent_RunArgs = {
  id: Scalars['String']['input'];
  input: AgentRunUpdateInput;
};


export type MutationUpdate_Background_SettingArgs = {
  enabled: Scalars['Boolean']['input'];
};


export type MutationUpdate_Global_Mcp_Setup_SettingArgs = {
  decision: Scalars['String']['input'];
};


export type MutationUpdate_Instant_Launch_SettingArgs = {
  auto_close: Scalars['Boolean']['input'];
  default_host?: InputMaybe<Scalars['String']['input']>;
  initial_prompt: Scalars['String']['input'];
};


export type MutationUpdate_Issue_TypeArgs = {
  color?: InputMaybe<Scalars['String']['input']>;
  id: Scalars['String']['input'];
  name?: InputMaybe<Scalars['String']['input']>;
  sort_order?: InputMaybe<Scalars['Int']['input']>;
  start_state_id?: InputMaybe<Scalars['String']['input']>;
  workflow_revision?: InputMaybe<Scalars['Int']['input']>;
};


export type MutationUpdate_Issue_Type_TransitionArgs = {
  agent_allowed: Scalars['Boolean']['input'];
  from_state_id: Scalars['String']['input'];
  handoff: Scalars['Boolean']['input'];
  issue_type_id: Scalars['String']['input'];
  to_state_id: Scalars['String']['input'];
  workflow_revision: Scalars['Int']['input'];
};


export type MutationUpdate_Keybinding_SettingArgs = {
  value: Scalars['Json']['input'];
};


export type MutationUpdate_Launch_Choice_SettingArgs = {
  target: Scalars['String']['input'];
  value?: InputMaybe<Scalars['Json']['input']>;
};


export type MutationUpdate_Module_PresentationArgs = {
  module_id: Scalars['String']['input'];
  tab_hidden: Scalars['Boolean']['input'];
};


export type MutationUpdate_PersonArgs = {
  id: Scalars['String']['input'];
  name: Scalars['String']['input'];
};


export type MutationUpdate_ProjectArgs = {
  description?: InputMaybe<Scalars['String']['input']>;
  id: Scalars['String']['input'];
  name?: InputMaybe<Scalars['String']['input']>;
};


export type MutationUpdate_Provider_CatalogArgs = {
  activated_providers: Array<Scalars['String']['input']>;
  codex_profiles: Array<Scalars['String']['input']>;
  default_model?: InputMaybe<Scalars['String']['input']>;
  default_profile?: InputMaybe<Scalars['String']['input']>;
  default_provider?: InputMaybe<Scalars['String']['input']>;
  default_reasoning?: InputMaybe<Scalars['String']['input']>;
};


export type MutationUpdate_Remote_Launch_SettingArgs = {
  enabled: Scalars['Boolean']['input'];
};


export type MutationUpdate_Resume_Point_SettingArgs = {
  value: Scalars['Json']['input'];
};


export type MutationUpdate_SprintArgs = {
  carryover_sprint_id?: InputMaybe<Scalars['String']['input']>;
  id: Scalars['String']['input'];
  name?: InputMaybe<Scalars['String']['input']>;
  status?: InputMaybe<Scalars['String']['input']>;
  suggestion_run_id?: InputMaybe<Scalars['String']['input']>;
};


export type MutationUpdate_Sprint_GoalArgs = {
  id: Scalars['String']['input'];
  text: Scalars['String']['input'];
};


export type MutationUpdate_Sprint_SuggestionArgs = {
  id: Scalars['String']['input'];
  proposed_name?: InputMaybe<Scalars['String']['input']>;
  status: Scalars['String']['input'];
};


export type MutationUpdate_StateArgs = {
  color?: InputMaybe<Scalars['String']['input']>;
  group?: InputMaybe<Scalars['String']['input']>;
  id: Scalars['String']['input'];
  name?: InputMaybe<Scalars['String']['input']>;
  sort_order?: InputMaybe<Scalars['Int']['input']>;
};


export type MutationUpdate_Viewer_LeaseArgs = {
  agent_run_id: Scalars['String']['input'];
  generation: Scalars['String']['input'];
  viewer_id: Scalars['String']['input'];
};


export type MutationUpdate_Work_ItemArgs = {
  blocked_by_ids?: InputMaybe<Array<Scalars['String']['input']>>;
  description?: InputMaybe<Scalars['String']['input']>;
  id: Scalars['String']['input'];
  is_archived?: InputMaybe<Scalars['Boolean']['input']>;
  issue_type_id?: InputMaybe<Scalars['String']['input']>;
  name?: InputMaybe<Scalars['String']['input']>;
  parent_id?: InputMaybe<Scalars['String']['input']>;
  sprint_id?: InputMaybe<Scalars['String']['input']>;
  state_id?: InputMaybe<Scalars['String']['input']>;
  tag_names?: InputMaybe<Array<Scalars['String']['input']>>;
  workspace_tab_order?: InputMaybe<Scalars['Json']['input']>;
};


export type MutationUpsert_Issue_Type_Launch_BindingArgs = {
  auto_start?: InputMaybe<Scalars['Boolean']['input']>;
  issue_type_id: Scalars['String']['input'];
  model_id?: InputMaybe<Scalars['String']['input']>;
  pipeline?: InputMaybe<Scalars['Json']['input']>;
  profile?: InputMaybe<Scalars['String']['input']>;
  prompt?: InputMaybe<Scalars['String']['input']>;
  reasoning_id?: InputMaybe<Scalars['String']['input']>;
  required_skills?: InputMaybe<Array<Scalars['String']['input']>>;
  stage_skills?: InputMaybe<Array<Scalars['String']['input']>>;
  state_id: Scalars['String']['input'];
  subtree_run_enabled?: InputMaybe<Scalars['Boolean']['input']>;
  workflow_revision: Scalars['Int']['input'];
};


export type MutationWorktrackerIssuetypeCreateOneArgs = {
  data: WorktrackerIssuetypeInsertInput;
};


export type MutationWorktrackerSprintCreateOneArgs = {
  data: WorktrackerSprintInsertInput;
};


export type MutationWorktree_CleanupArgs = {
  confirmed: Scalars['Boolean']['input'];
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_CommitArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_Commit_PushArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_CreateArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_DiscardArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_MergeArgs = {
  confirmation_token: Scalars['String']['input'];
  destination_branch: Scalars['String']['input'];
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_Merge_AbortArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_Merge_FinishArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_Pull_Request_CreateArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_Pull_Request_Follow_UpArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_Pull_Request_Merge_PrepareArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_Pull_Request_ReplaceArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type MutationWorktree_PushArgs = {
  operation_id: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};

export type OffsetInput = {
  limit: Scalars['Int']['input'];
  offset: Scalars['Int']['input'];
};

export type OrderByEnum =
  | 'ASC'
  | 'DESC';

export type PageInfo = {
  __typename?: 'PageInfo';
  endCursor?: Maybe<Scalars['String']['output']>;
  hasNextPage: Scalars['Boolean']['output'];
  hasPreviousPage: Scalars['Boolean']['output'];
  startCursor?: Maybe<Scalars['String']['output']>;
};

export type PageInput = {
  limit: Scalars['Int']['input'];
  page: Scalars['Int']['input'];
};

export type PaginationInfo = {
  __typename?: 'PaginationInfo';
  current: Scalars['Int']['output'];
  offset: Scalars['Int']['output'];
  pages: Scalars['Int']['output'];
  total: Scalars['Int']['output'];
};

export type PaginationInput =
  { cursor: CursorInput; offset?: never; page?: never; }
  |  { cursor?: never; offset: OffsetInput; page?: never; }
  |  { cursor?: never; offset?: never; page: PageInput; };

export type ProviderCatalog = {
  __typename?: 'ProviderCatalog';
  agent_models: Array<WorktrackerAgentmodel>;
  codex_profiles: Array<Scalars['String']['output']>;
  configurable_providers: Array<WorktrackerProvider>;
  global_default?: Maybe<GlobalLaunchDefault>;
  providers: Array<WorktrackerProvider>;
  reasoning_levels: Array<WorktrackerReasoninglevel>;
};

export type PullRequestCreationResult = {
  __typename?: 'PullRequestCreationResult';
  base_branch: Scalars['String']['output'];
  body: Scalars['String']['output'];
  branch: Scalars['String']['output'];
  message_source: Scalars['String']['output'];
  operation_id: Scalars['String']['output'];
  pushed: Scalars['Boolean']['output'];
  title: Scalars['String']['output'];
  uncommitted_work_excluded: Scalars['Boolean']['output'];
  url: Scalars['String']['output'];
};

export type PullRequestStatusView = {
  __typename?: 'PullRequestStatusView';
  follow_up_eligible: Scalars['Boolean']['output'];
  head_commit?: Maybe<Scalars['String']['output']>;
  integrated: Scalars['Boolean']['output'];
  merge_preparation_eligible: Scalars['Boolean']['output'];
  post_merge_work: Scalars['Boolean']['output'];
  reason?: Maybe<Scalars['String']['output']>;
  replacement_eligible: Scalars['Boolean']['output'];
  state: Scalars['String']['output'];
  target_branch?: Maybe<Scalars['String']['output']>;
  url?: Maybe<Scalars['String']['output']>;
};

export type Query = {
  __typename?: 'Query';
  agentExecutions: AgentExecutionsConnection;
  agentRunViewerLeases: AgentRunViewerLeasesConnection;
  agentRuns: AgentRunsConnection;
  agentTerminalSessions: AgentTerminalSessionsConnection;
  agent_run_holdings: Array<AgentRunHolding>;
  automation_attempts: Array<AutomationAttemptProjection>;
  background_setting?: Maybe<KeybindingSetting>;
  boardMacs: BoardMacsConnection;
  boardModuleFolderPresence: BoardModuleFolderPresenceConnection;
  boardPeople: BoardPeopleConnection;
  boardWorktreePresence: BoardWorktreePresenceConnection;
  designDocuments: DesignDocumentsConnection;
  directory_completions: Array<Scalars['String']['output']>;
  global_mcp_setup_setting?: Maybe<KeybindingSetting>;
  graphRuns: GraphRunsConnection;
  instant_launch_setting?: Maybe<KeybindingSetting>;
  instant_run_ticket_title?: Maybe<Scalars['String']['output']>;
  instant_run_tickets: Array<InstantRunTicket>;
  keybinding_setting?: Maybe<KeybindingSetting>;
  launch_choice_setting?: Maybe<KeybindingSetting>;
  launch_skill_availability: LaunchSkillAvailabilityPayload;
  migrationProbes: MigrationProbesConnection;
  moduleLinks: ModuleLinksConnection;
  module_file_diff: FileDiffView;
  module_version_control: ModuleVersionControlView;
  provider_catalog: ProviderCatalog;
  remote_launch_setting?: Maybe<KeybindingSetting>;
  resumable_terminal_sessions: Array<AgentRuns>;
  resume_point_setting?: Maybe<KeybindingSetting>;
  shipRecords: ShipRecordsConnection;
  stagePipelineRuns: StagePipelineRunsConnection;
  stagePipelineStepAttempts: StagePipelineStepAttemptsConnection;
  worktrackerAgentmodel: WorktrackerAgentmodelConnection;
  worktrackerAgentmodelreasoninglevel: WorktrackerAgentmodelreasoninglevelConnection;
  worktrackerAttachment: WorktrackerAttachmentConnection;
  worktrackerIssue: WorktrackerIssueConnection;
  worktrackerIssueBlockedBy: WorktrackerIssueBlockedByConnection;
  worktrackerIssueLabels: WorktrackerIssueLabelsConnection;
  worktrackerIssuetype: WorktrackerIssuetypeConnection;
  worktrackerIssuetypetransition: WorktrackerIssuetypetransitionConnection;
  worktrackerLabel: WorktrackerLabelConnection;
  worktrackerLaunchbinding: WorktrackerLaunchbindingConnection;
  worktrackerModulepresentation: WorktrackerModulepresentationConnection;
  worktrackerProject: WorktrackerProjectConnection;
  worktrackerProvider: WorktrackerProviderConnection;
  worktrackerReasoninglevel: WorktrackerReasoninglevelConnection;
  worktrackerSprint: WorktrackerSprintConnection;
  worktrackerSprintGoal: WorktrackerSprintGoalConnection;
  worktrackerSprintSuggestion: WorktrackerSprintSuggestionConnection;
  worktrackerState: WorktrackerStateConnection;
  worktrackerTicketHistory: WorktrackerTicketHistoryConnection;
  worktrackerTransitionoccurrence: WorktrackerTransitionoccurrenceConnection;
  worktree_changes: WorktreeChangesView;
  worktree_file_diff: FileDiffView;
  worktree_merge_preview: WorktreeMergePreviewView;
  worktree_merge_recovery?: Maybe<WorktreeMergeResult>;
  worktree_status: WorktreeStatusView;
  worktrees: WorktreesConnection;
};


export type QueryAgentExecutionsArgs = {
  filters?: InputMaybe<AgentExecutionsFilterInput>;
  having?: InputMaybe<AgentExecutionsHavingInput>;
  orderBy?: InputMaybe<AgentExecutionsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryAgentRunViewerLeasesArgs = {
  filters?: InputMaybe<AgentRunViewerLeasesFilterInput>;
  having?: InputMaybe<AgentRunViewerLeasesHavingInput>;
  orderBy?: InputMaybe<AgentRunViewerLeasesOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryAgentRunsArgs = {
  filters?: InputMaybe<AgentRunsFilterInput>;
  having?: InputMaybe<AgentRunsHavingInput>;
  orderBy?: InputMaybe<AgentRunsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryAgentTerminalSessionsArgs = {
  filters?: InputMaybe<AgentTerminalSessionsFilterInput>;
  having?: InputMaybe<AgentTerminalSessionsHavingInput>;
  orderBy?: InputMaybe<AgentTerminalSessionsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryAgent_Run_HoldingsArgs = {
  project_id: Scalars['String']['input'];
  task_id?: InputMaybe<Scalars['String']['input']>;
};


export type QueryAutomation_AttemptsArgs = {
  project_id: Scalars['String']['input'];
  task_id?: InputMaybe<Scalars['String']['input']>;
};


export type QueryBoardMacsArgs = {
  filters?: InputMaybe<BoardMacsFilterInput>;
  having?: InputMaybe<BoardMacsHavingInput>;
  orderBy?: InputMaybe<BoardMacsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryBoardModuleFolderPresenceArgs = {
  filters?: InputMaybe<BoardModuleFolderPresenceFilterInput>;
  having?: InputMaybe<BoardModuleFolderPresenceHavingInput>;
  orderBy?: InputMaybe<BoardModuleFolderPresenceOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryBoardPeopleArgs = {
  filters?: InputMaybe<BoardPeopleFilterInput>;
  having?: InputMaybe<BoardPeopleHavingInput>;
  orderBy?: InputMaybe<BoardPeopleOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryBoardWorktreePresenceArgs = {
  filters?: InputMaybe<BoardWorktreePresenceFilterInput>;
  having?: InputMaybe<BoardWorktreePresenceHavingInput>;
  orderBy?: InputMaybe<BoardWorktreePresenceOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryDesignDocumentsArgs = {
  filters?: InputMaybe<DesignDocumentsFilterInput>;
  having?: InputMaybe<DesignDocumentsHavingInput>;
  orderBy?: InputMaybe<DesignDocumentsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryDirectory_CompletionsArgs = {
  path: Scalars['String']['input'];
};


export type QueryGraphRunsArgs = {
  filters?: InputMaybe<GraphRunsFilterInput>;
  having?: InputMaybe<GraphRunsHavingInput>;
  orderBy?: InputMaybe<GraphRunsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryInstant_Run_Ticket_TitleArgs = {
  agent_run_id: Scalars['String']['input'];
};


export type QueryInstant_Run_TicketsArgs = {
  module_id?: InputMaybe<Scalars['String']['input']>;
  project_id: Scalars['String']['input'];
};


export type QueryLaunch_Skill_AvailabilityArgs = {
  agent?: InputMaybe<Scalars['String']['input']>;
  module_id: Scalars['String']['input'];
  names: Array<Scalars['String']['input']>;
  profile?: InputMaybe<Scalars['String']['input']>;
};


export type QueryMigrationProbesArgs = {
  filters?: InputMaybe<MigrationProbesFilterInput>;
  having?: InputMaybe<MigrationProbesHavingInput>;
  orderBy?: InputMaybe<MigrationProbesOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryModuleLinksArgs = {
  filters?: InputMaybe<ModuleLinksFilterInput>;
  having?: InputMaybe<ModuleLinksHavingInput>;
  orderBy?: InputMaybe<ModuleLinksOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryModule_File_DiffArgs = {
  module_id: Scalars['String']['input'];
  path: Scalars['String']['input'];
};


export type QueryModule_Version_ControlArgs = {
  module_id: Scalars['String']['input'];
};


export type QueryResumable_Terminal_SessionsArgs = {
  module_id?: InputMaybe<Scalars['String']['input']>;
  project_id?: InputMaybe<Scalars['String']['input']>;
  task_id?: InputMaybe<Scalars['String']['input']>;
};


export type QueryShipRecordsArgs = {
  filters?: InputMaybe<ShipRecordsFilterInput>;
  having?: InputMaybe<ShipRecordsHavingInput>;
  orderBy?: InputMaybe<ShipRecordsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryStagePipelineRunsArgs = {
  filters?: InputMaybe<StagePipelineRunsFilterInput>;
  having?: InputMaybe<StagePipelineRunsHavingInput>;
  orderBy?: InputMaybe<StagePipelineRunsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryStagePipelineStepAttemptsArgs = {
  filters?: InputMaybe<StagePipelineStepAttemptsFilterInput>;
  having?: InputMaybe<StagePipelineStepAttemptsHavingInput>;
  orderBy?: InputMaybe<StagePipelineStepAttemptsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerAgentmodelArgs = {
  filters?: InputMaybe<WorktrackerAgentmodelFilterInput>;
  having?: InputMaybe<WorktrackerAgentmodelHavingInput>;
  orderBy?: InputMaybe<WorktrackerAgentmodelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerAgentmodelreasoninglevelArgs = {
  filters?: InputMaybe<WorktrackerAgentmodelreasoninglevelFilterInput>;
  having?: InputMaybe<WorktrackerAgentmodelreasoninglevelHavingInput>;
  orderBy?: InputMaybe<WorktrackerAgentmodelreasoninglevelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerAttachmentArgs = {
  filters?: InputMaybe<WorktrackerAttachmentFilterInput>;
  having?: InputMaybe<WorktrackerAttachmentHavingInput>;
  orderBy?: InputMaybe<WorktrackerAttachmentOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerIssueArgs = {
  filters?: InputMaybe<WorktrackerIssueFilterInput>;
  having?: InputMaybe<WorktrackerIssueHavingInput>;
  orderBy?: InputMaybe<WorktrackerIssueOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerIssueBlockedByArgs = {
  filters?: InputMaybe<WorktrackerIssueBlockedByFilterInput>;
  having?: InputMaybe<WorktrackerIssueBlockedByHavingInput>;
  orderBy?: InputMaybe<WorktrackerIssueBlockedByOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerIssueLabelsArgs = {
  filters?: InputMaybe<WorktrackerIssueLabelsFilterInput>;
  having?: InputMaybe<WorktrackerIssueLabelsHavingInput>;
  orderBy?: InputMaybe<WorktrackerIssueLabelsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerIssuetypeArgs = {
  filters?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  having?: InputMaybe<WorktrackerIssuetypeHavingInput>;
  orderBy?: InputMaybe<WorktrackerIssuetypeOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerIssuetypetransitionArgs = {
  filters?: InputMaybe<WorktrackerIssuetypetransitionFilterInput>;
  having?: InputMaybe<WorktrackerIssuetypetransitionHavingInput>;
  orderBy?: InputMaybe<WorktrackerIssuetypetransitionOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerLabelArgs = {
  filters?: InputMaybe<WorktrackerLabelFilterInput>;
  having?: InputMaybe<WorktrackerLabelHavingInput>;
  orderBy?: InputMaybe<WorktrackerLabelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerLaunchbindingArgs = {
  filters?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
  having?: InputMaybe<WorktrackerLaunchbindingHavingInput>;
  orderBy?: InputMaybe<WorktrackerLaunchbindingOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerModulepresentationArgs = {
  filters?: InputMaybe<WorktrackerModulepresentationFilterInput>;
  having?: InputMaybe<WorktrackerModulepresentationHavingInput>;
  orderBy?: InputMaybe<WorktrackerModulepresentationOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerProjectArgs = {
  filters?: InputMaybe<WorktrackerProjectFilterInput>;
  having?: InputMaybe<WorktrackerProjectHavingInput>;
  orderBy?: InputMaybe<WorktrackerProjectOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerProviderArgs = {
  filters?: InputMaybe<WorktrackerProviderFilterInput>;
  having?: InputMaybe<WorktrackerProviderHavingInput>;
  orderBy?: InputMaybe<WorktrackerProviderOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerReasoninglevelArgs = {
  filters?: InputMaybe<WorktrackerReasoninglevelFilterInput>;
  having?: InputMaybe<WorktrackerReasoninglevelHavingInput>;
  orderBy?: InputMaybe<WorktrackerReasoninglevelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerSprintArgs = {
  filters?: InputMaybe<WorktrackerSprintFilterInput>;
  having?: InputMaybe<WorktrackerSprintHavingInput>;
  orderBy?: InputMaybe<WorktrackerSprintOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerSprintGoalArgs = {
  filters?: InputMaybe<WorktrackerSprintGoalFilterInput>;
  having?: InputMaybe<WorktrackerSprintGoalHavingInput>;
  orderBy?: InputMaybe<WorktrackerSprintGoalOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerSprintSuggestionArgs = {
  filters?: InputMaybe<WorktrackerSprintSuggestionFilterInput>;
  having?: InputMaybe<WorktrackerSprintSuggestionHavingInput>;
  orderBy?: InputMaybe<WorktrackerSprintSuggestionOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerStateArgs = {
  filters?: InputMaybe<WorktrackerStateFilterInput>;
  having?: InputMaybe<WorktrackerStateHavingInput>;
  orderBy?: InputMaybe<WorktrackerStateOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerTicketHistoryArgs = {
  filters?: InputMaybe<WorktrackerTicketHistoryFilterInput>;
  having?: InputMaybe<WorktrackerTicketHistoryHavingInput>;
  orderBy?: InputMaybe<WorktrackerTicketHistoryOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktrackerTransitionoccurrenceArgs = {
  filters?: InputMaybe<WorktrackerTransitionoccurrenceFilterInput>;
  having?: InputMaybe<WorktrackerTransitionoccurrenceHavingInput>;
  orderBy?: InputMaybe<WorktrackerTransitionoccurrenceOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type QueryWorktree_ChangesArgs = {
  task_id: Scalars['String']['input'];
};


export type QueryWorktree_File_DiffArgs = {
  path: Scalars['String']['input'];
  task_id: Scalars['String']['input'];
};


export type QueryWorktree_Merge_PreviewArgs = {
  destination_branch?: InputMaybe<Scalars['String']['input']>;
  task_id: Scalars['String']['input'];
};


export type QueryWorktree_Merge_RecoveryArgs = {
  task_id: Scalars['String']['input'];
};


export type QueryWorktree_StatusArgs = {
  task_id: Scalars['String']['input'];
};


export type QueryWorktreesArgs = {
  filters?: InputMaybe<WorktreesFilterInput>;
  having?: InputMaybe<WorktreesHavingInput>;
  orderBy?: InputMaybe<WorktreesOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type RepositoryCommandResult = {
  __typename?: 'RepositoryCommandResult';
  dirty: Scalars['Boolean']['output'];
  head_commit: Scalars['String']['output'];
  message_source: Scalars['String']['output'];
  operation_id: Scalars['String']['output'];
  subject: Scalars['String']['output'];
  uncommitted_work_excluded: Scalars['Boolean']['output'];
  unpushed_count: Scalars['Int']['output'];
};

export type RunNowIssueTypePayload = {
  __typename?: 'RunNowIssueTypePayload';
  id: Scalars['String']['output'];
  name: Scalars['String']['output'];
};

export type RunNowPayload = {
  __typename?: 'RunNowPayload';
  code: Scalars['String']['output'];
  committed_issue_type?: Maybe<RunNowIssueTypePayload>;
  committed_state?: Maybe<RunNowStatePayload>;
  detail: Scalars['String']['output'];
  remedy?: Maybe<Scalars['String']['output']>;
  run?: Maybe<RunNowRunPayload>;
  target_id: Scalars['String']['output'];
};

export type RunNowRunPayload = {
  __typename?: 'RunNowRunPayload';
  agent: Scalars['String']['output'];
  agent_run_id: Scalars['String']['output'];
  target_id: Scalars['String']['output'];
};

export type RunNowStatePayload = {
  __typename?: 'RunNowStatePayload';
  id: Scalars['String']['output'];
  name: Scalars['String']['output'];
};

export type RunStatusCaughtUp = {
  __typename?: 'RunStatusCaughtUp';
  cursor: Scalars['Int']['output'];
  project_id: Scalars['String']['output'];
};

export type RunStatusEvent = {
  __typename?: 'RunStatusEvent';
  agent_run_id?: Maybe<Scalars['String']['output']>;
  automation_attempt_id?: Maybe<Scalars['String']['output']>;
  committed_at: Scalars['String']['output'];
  cursor: Scalars['Int']['output'];
  event_id: Scalars['String']['output'];
  event_kind: Scalars['String']['output'];
  payload: Scalars['Json']['output'];
  payload_version: Scalars['Int']['output'];
  project_id: Scalars['String']['output'];
  subject_id: Scalars['String']['output'];
  subject_kind: Scalars['String']['output'];
  work_item_id?: Maybe<Scalars['String']['output']>;
};

export type RunStatusFailed = {
  __typename?: 'RunStatusFailed';
  code: Scalars['String']['output'];
  message: Scalars['String']['output'];
};

export type RunStatusFrame = RunStatusCaughtUp | RunStatusEvent | RunStatusFailed | RunStatusResetRequired | RunStatusSnapshot;

export type RunStatusResetRequired = {
  __typename?: 'RunStatusResetRequired';
  cursor: Scalars['Int']['output'];
  project_id: Scalars['String']['output'];
  reason: Scalars['String']['output'];
};

export type RunStatusSnapshot = {
  __typename?: 'RunStatusSnapshot';
  at: Scalars['String']['output'];
  automation_attempts: Array<AutomationAttemptProjection>;
  cursor: Scalars['Int']['output'];
  project_id: Scalars['String']['output'];
  runs: Array<AgentRunHolding>;
};

export type ShipRecords = {
  __typename?: 'ShipRecords';
  actedAt: Scalars['String']['output'];
  branch: Scalars['String']['output'];
  checkoutKind: Scalars['String']['output'];
  checkoutLabel: Scalars['String']['output'];
  commitShas: Scalars['Json']['output'];
  id: Scalars['String']['output'];
  issue?: Maybe<WorktrackerIssue>;
  moduleId: Scalars['String']['output'];
  operationId: Scalars['String']['output'];
  prHeadCommit?: Maybe<Scalars['String']['output']>;
  prNumber?: Maybe<Scalars['Int']['output']>;
  prRefreshedAt?: Maybe<Scalars['String']['output']>;
  prState?: Maybe<Scalars['String']['output']>;
  prTargetBranch?: Maybe<Scalars['String']['output']>;
  prUrl?: Maybe<Scalars['String']['output']>;
  steps: Scalars['Json']['output'];
  taskId?: Maybe<Scalars['String']['output']>;
};

export type ShipRecordsConnection = {
  __typename?: 'ShipRecordsConnection';
  edges: Array<ShipRecordsEdge>;
  nodes: Array<ShipRecords>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type ShipRecordsEdge = {
  __typename?: 'ShipRecordsEdge';
  cursor: Scalars['String']['output'];
  node: ShipRecords;
};

export type ShipRecordsFilterInput = {
  actedAt?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<ShipRecordsFilterInput>>;
  branch?: InputMaybe<StringFilterInput>;
  checkoutKind?: InputMaybe<StringFilterInput>;
  checkoutLabel?: InputMaybe<StringFilterInput>;
  commitShas?: InputMaybe<JsonFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<ShipRecordsFilterInput>;
  operationId?: InputMaybe<StringFilterInput>;
  or?: InputMaybe<Array<ShipRecordsFilterInput>>;
  prHeadCommit?: InputMaybe<StringFilterInput>;
  prNumber?: InputMaybe<IntegerFilterInput>;
  prRefreshedAt?: InputMaybe<StringFilterInput>;
  prState?: InputMaybe<StringFilterInput>;
  prTargetBranch?: InputMaybe<StringFilterInput>;
  prUrl?: InputMaybe<StringFilterInput>;
  steps?: InputMaybe<JsonFilterInput>;
  taskId?: InputMaybe<StringFilterInput>;
};

export type ShipRecordsHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
};

export type ShipRecordsOrderInput = {
  actedAt?: InputMaybe<OrderByEnum>;
  branch?: InputMaybe<OrderByEnum>;
  checkoutKind?: InputMaybe<OrderByEnum>;
  checkoutLabel?: InputMaybe<OrderByEnum>;
  commitShas?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  operationId?: InputMaybe<OrderByEnum>;
  prHeadCommit?: InputMaybe<OrderByEnum>;
  prNumber?: InputMaybe<OrderByEnum>;
  prRefreshedAt?: InputMaybe<OrderByEnum>;
  prState?: InputMaybe<OrderByEnum>;
  prTargetBranch?: InputMaybe<OrderByEnum>;
  prUrl?: InputMaybe<OrderByEnum>;
  steps?: InputMaybe<OrderByEnum>;
  taskId?: InputMaybe<OrderByEnum>;
};

export type StagePipelineRuns = {
  __typename?: 'StagePipelineRuns';
  agentRunId?: Maybe<Scalars['String']['output']>;
  checkoutPath: Scalars['String']['output'];
  createdAt: Scalars['String']['output'];
  currentStepIndex: Scalars['Int']['output'];
  decisionId: Scalars['String']['output'];
  heldReason?: Maybe<Scalars['String']['output']>;
  id: Scalars['String']['output'];
  issueId: Scalars['String']['output'];
  issueTypeId: Scalars['String']['output'];
  pipelineSnapshot: Scalars['String']['output'];
  stateId: Scalars['String']['output'];
  status: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
  workflowRevision: Scalars['Int']['output'];
  worktreeId?: Maybe<Scalars['String']['output']>;
};

export type StagePipelineRunsConnection = {
  __typename?: 'StagePipelineRunsConnection';
  edges: Array<StagePipelineRunsEdge>;
  nodes: Array<StagePipelineRuns>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type StagePipelineRunsEdge = {
  __typename?: 'StagePipelineRunsEdge';
  cursor: Scalars['String']['output'];
  node: StagePipelineRuns;
};

export type StagePipelineRunsFilterInput = {
  agentRunId?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<StagePipelineRunsFilterInput>>;
  checkoutPath?: InputMaybe<StringFilterInput>;
  createdAt?: InputMaybe<StringFilterInput>;
  currentStepIndex?: InputMaybe<IntegerFilterInput>;
  decisionId?: InputMaybe<StringFilterInput>;
  heldReason?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  issueId?: InputMaybe<StringFilterInput>;
  issueTypeId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<StagePipelineRunsFilterInput>;
  or?: InputMaybe<Array<StagePipelineRunsFilterInput>>;
  pipelineSnapshot?: InputMaybe<StringFilterInput>;
  stateId?: InputMaybe<StringFilterInput>;
  status?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<StringFilterInput>;
  workflowRevision?: InputMaybe<IntegerFilterInput>;
  worktreeId?: InputMaybe<StringFilterInput>;
};

export type StagePipelineRunsHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type StagePipelineRunsOrderInput = {
  agentRunId?: InputMaybe<OrderByEnum>;
  checkoutPath?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  currentStepIndex?: InputMaybe<OrderByEnum>;
  decisionId?: InputMaybe<OrderByEnum>;
  heldReason?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  issueId?: InputMaybe<OrderByEnum>;
  issueTypeId?: InputMaybe<OrderByEnum>;
  pipelineSnapshot?: InputMaybe<OrderByEnum>;
  stateId?: InputMaybe<OrderByEnum>;
  status?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
  workflowRevision?: InputMaybe<OrderByEnum>;
  worktreeId?: InputMaybe<OrderByEnum>;
};

export type StagePipelineStepAttempts = {
  __typename?: 'StagePipelineStepAttempts';
  agentRunId?: Maybe<Scalars['String']['output']>;
  agentSummary?: Maybe<Scalars['String']['output']>;
  attemptNumber: Scalars['Int']['output'];
  baseTip?: Maybe<Scalars['String']['output']>;
  createdAt: Scalars['String']['output'];
  deliveryMarker?: Maybe<Scalars['String']['output']>;
  exitCode?: Maybe<Scalars['Int']['output']>;
  failureReason?: Maybe<Scalars['String']['output']>;
  fullLogPath?: Maybe<Scalars['String']['output']>;
  id: Scalars['String']['output'];
  integratedRange?: Maybe<Scalars['String']['output']>;
  mergePhase?: Maybe<Scalars['String']['output']>;
  output?: Maybe<Scalars['String']['output']>;
  pipelineRunId: Scalars['String']['output'];
  purpose: Scalars['String']['output'];
  requestedAt?: Maybe<Scalars['String']['output']>;
  status: Scalars['String']['output'];
  stepId: Scalars['String']['output'];
  stepIndex: Scalars['Int']['output'];
  stepKind: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
};

export type StagePipelineStepAttemptsConnection = {
  __typename?: 'StagePipelineStepAttemptsConnection';
  edges: Array<StagePipelineStepAttemptsEdge>;
  nodes: Array<StagePipelineStepAttempts>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type StagePipelineStepAttemptsEdge = {
  __typename?: 'StagePipelineStepAttemptsEdge';
  cursor: Scalars['String']['output'];
  node: StagePipelineStepAttempts;
};

export type StagePipelineStepAttemptsFilterInput = {
  agentRunId?: InputMaybe<StringFilterInput>;
  agentSummary?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<StagePipelineStepAttemptsFilterInput>>;
  attemptNumber?: InputMaybe<IntegerFilterInput>;
  baseTip?: InputMaybe<StringFilterInput>;
  createdAt?: InputMaybe<StringFilterInput>;
  deliveryMarker?: InputMaybe<StringFilterInput>;
  exitCode?: InputMaybe<IntegerFilterInput>;
  failureReason?: InputMaybe<StringFilterInput>;
  fullLogPath?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  integratedRange?: InputMaybe<StringFilterInput>;
  mergePhase?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<StagePipelineStepAttemptsFilterInput>;
  or?: InputMaybe<Array<StagePipelineStepAttemptsFilterInput>>;
  output?: InputMaybe<StringFilterInput>;
  pipelineRunId?: InputMaybe<StringFilterInput>;
  purpose?: InputMaybe<StringFilterInput>;
  requestedAt?: InputMaybe<StringFilterInput>;
  status?: InputMaybe<StringFilterInput>;
  stepId?: InputMaybe<StringFilterInput>;
  stepIndex?: InputMaybe<IntegerFilterInput>;
  stepKind?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<StringFilterInput>;
};

export type StagePipelineStepAttemptsHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type StagePipelineStepAttemptsOrderInput = {
  agentRunId?: InputMaybe<OrderByEnum>;
  agentSummary?: InputMaybe<OrderByEnum>;
  attemptNumber?: InputMaybe<OrderByEnum>;
  baseTip?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  deliveryMarker?: InputMaybe<OrderByEnum>;
  exitCode?: InputMaybe<OrderByEnum>;
  failureReason?: InputMaybe<OrderByEnum>;
  fullLogPath?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  integratedRange?: InputMaybe<OrderByEnum>;
  mergePhase?: InputMaybe<OrderByEnum>;
  output?: InputMaybe<OrderByEnum>;
  pipelineRunId?: InputMaybe<OrderByEnum>;
  purpose?: InputMaybe<OrderByEnum>;
  requestedAt?: InputMaybe<OrderByEnum>;
  status?: InputMaybe<OrderByEnum>;
  stepId?: InputMaybe<OrderByEnum>;
  stepIndex?: InputMaybe<OrderByEnum>;
  stepKind?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type StringFilterInput = {
  between?: InputMaybe<Array<Scalars['String']['input']>>;
  ci_eq?: InputMaybe<Scalars['String']['input']>;
  contains?: InputMaybe<Scalars['String']['input']>;
  ends_with?: InputMaybe<Scalars['String']['input']>;
  eq?: InputMaybe<Scalars['String']['input']>;
  gt?: InputMaybe<Scalars['String']['input']>;
  gte?: InputMaybe<Scalars['String']['input']>;
  is_in?: InputMaybe<Array<Scalars['String']['input']>>;
  is_not_in?: InputMaybe<Array<Scalars['String']['input']>>;
  is_null?: InputMaybe<Scalars['Boolean']['input']>;
  like?: InputMaybe<Scalars['String']['input']>;
  lt?: InputMaybe<Scalars['String']['input']>;
  lte?: InputMaybe<Scalars['String']['input']>;
  ne?: InputMaybe<Scalars['String']['input']>;
  not_between?: InputMaybe<Array<Scalars['String']['input']>>;
  not_like?: InputMaybe<Scalars['String']['input']>;
  starts_with?: InputMaybe<Scalars['String']['input']>;
};

export type Subscription = {
  __typename?: 'Subscription';
  instant_run_ticket_title_restarted: Scalars['Boolean']['output'];
  run_status_stream: RunStatusFrame;
};


export type SubscriptionRun_Status_StreamArgs = {
  after_cursor?: InputMaybe<Scalars['Int']['input']>;
  project_id: Scalars['String']['input'];
};

export type TerminalOutputObservation = {
  __typename?: 'TerminalOutputObservation';
  advanced: Scalars['Boolean']['output'];
  last_output_at?: Maybe<Scalars['String']['output']>;
  output_sequence: Scalars['Int']['output'];
};

export type TextFilterInput = {
  between?: InputMaybe<Array<Scalars['String']['input']>>;
  eq?: InputMaybe<Scalars['String']['input']>;
  gt?: InputMaybe<Scalars['String']['input']>;
  gte?: InputMaybe<Scalars['String']['input']>;
  is_in?: InputMaybe<Array<Scalars['String']['input']>>;
  is_not_in?: InputMaybe<Array<Scalars['String']['input']>>;
  is_null?: InputMaybe<Scalars['Boolean']['input']>;
  lt?: InputMaybe<Scalars['String']['input']>;
  lte?: InputMaybe<Scalars['String']['input']>;
  ne?: InputMaybe<Scalars['String']['input']>;
  not_between?: InputMaybe<Array<Scalars['String']['input']>>;
};

export type WorkItemClosureFailureView = {
  __typename?: 'WorkItemClosureFailureView';
  code: Scalars['String']['output'];
  from_state?: Maybe<Scalars['String']['output']>;
  message: Scalars['String']['output'];
  to_state?: Maybe<Scalars['String']['output']>;
};

export type WorktrackerAgentmodel = {
  __typename?: 'WorktrackerAgentmodel';
  agentModelReasoningLevel: WorktrackerAgentmodelreasoninglevelConnection;
  id: Scalars['String']['output'];
  launchBinding: WorktrackerLaunchbindingConnection;
  name: Scalars['String']['output'];
  provider?: Maybe<WorktrackerProvider>;
  providerId: Scalars['String']['output'];
};


export type WorktrackerAgentmodelAgentModelReasoningLevelArgs = {
  filters?: InputMaybe<WorktrackerAgentmodelreasoninglevelFilterInput>;
  orderBy?: InputMaybe<WorktrackerAgentmodelreasoninglevelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerAgentmodelLaunchBindingArgs = {
  filters?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
  orderBy?: InputMaybe<WorktrackerLaunchbindingOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerAgentmodelConnection = {
  __typename?: 'WorktrackerAgentmodelConnection';
  edges: Array<WorktrackerAgentmodelEdge>;
  nodes: Array<WorktrackerAgentmodel>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerAgentmodelEdge = {
  __typename?: 'WorktrackerAgentmodelEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerAgentmodel;
};

export type WorktrackerAgentmodelFilterInput = {
  and?: InputMaybe<Array<WorktrackerAgentmodelFilterInput>>;
  id?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerAgentmodelFilterInput>;
  or?: InputMaybe<Array<WorktrackerAgentmodelFilterInput>>;
  providerId?: InputMaybe<StringFilterInput>;
};

export type WorktrackerAgentmodelHavingInput = {
  agentModelReasoningLevel?: InputMaybe<WorktrackerAgentmodelreasoninglevelFilterInput>;
  launchBinding?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
  provider?: InputMaybe<WorktrackerProviderFilterInput>;
};

export type WorktrackerAgentmodelOrderInput = {
  id?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  providerId?: InputMaybe<OrderByEnum>;
};

export type WorktrackerAgentmodelreasoninglevel = {
  __typename?: 'WorktrackerAgentmodelreasoninglevel';
  agentModel?: Maybe<WorktrackerAgentmodel>;
  agentModelId: Scalars['String']['output'];
  id: Scalars['Int']['output'];
  reasoningLevel?: Maybe<WorktrackerReasoninglevel>;
  reasoningLevelId: Scalars['String']['output'];
};

export type WorktrackerAgentmodelreasoninglevelConnection = {
  __typename?: 'WorktrackerAgentmodelreasoninglevelConnection';
  edges: Array<WorktrackerAgentmodelreasoninglevelEdge>;
  nodes: Array<WorktrackerAgentmodelreasoninglevel>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerAgentmodelreasoninglevelEdge = {
  __typename?: 'WorktrackerAgentmodelreasoninglevelEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerAgentmodelreasoninglevel;
};

export type WorktrackerAgentmodelreasoninglevelFilterInput = {
  agentModelId?: InputMaybe<StringFilterInput>;
  and?: InputMaybe<Array<WorktrackerAgentmodelreasoninglevelFilterInput>>;
  id?: InputMaybe<IntegerFilterInput>;
  not?: InputMaybe<WorktrackerAgentmodelreasoninglevelFilterInput>;
  or?: InputMaybe<Array<WorktrackerAgentmodelreasoninglevelFilterInput>>;
  reasoningLevelId?: InputMaybe<StringFilterInput>;
};

export type WorktrackerAgentmodelreasoninglevelHavingInput = {
  agentModel?: InputMaybe<WorktrackerAgentmodelFilterInput>;
  reasoningLevel?: InputMaybe<WorktrackerReasoninglevelFilterInput>;
};

export type WorktrackerAgentmodelreasoninglevelOrderInput = {
  agentModelId?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  reasoningLevelId?: InputMaybe<OrderByEnum>;
};

export type WorktrackerAttachment = {
  __typename?: 'WorktrackerAttachment';
  contentDigest?: Maybe<Scalars['String']['output']>;
  createdAt: Scalars['String']['output'];
  file: Scalars['String']['output'];
  filename: Scalars['String']['output'];
  id: Scalars['String']['output'];
  issue?: Maybe<WorktrackerIssue>;
  issueId: Scalars['String']['output'];
  mimeType: Scalars['String']['output'];
  size?: Maybe<Scalars['Int']['output']>;
};

export type WorktrackerAttachmentConnection = {
  __typename?: 'WorktrackerAttachmentConnection';
  edges: Array<WorktrackerAttachmentEdge>;
  nodes: Array<WorktrackerAttachment>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerAttachmentEdge = {
  __typename?: 'WorktrackerAttachmentEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerAttachment;
};

export type WorktrackerAttachmentFilterInput = {
  and?: InputMaybe<Array<WorktrackerAttachmentFilterInput>>;
  contentDigest?: InputMaybe<StringFilterInput>;
  createdAt?: InputMaybe<TextFilterInput>;
  file?: InputMaybe<StringFilterInput>;
  filename?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  issueId?: InputMaybe<StringFilterInput>;
  mimeType?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerAttachmentFilterInput>;
  or?: InputMaybe<Array<WorktrackerAttachmentFilterInput>>;
  size?: InputMaybe<IntegerFilterInput>;
};

export type WorktrackerAttachmentHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
};

export type WorktrackerAttachmentOrderInput = {
  contentDigest?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  file?: InputMaybe<OrderByEnum>;
  filename?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  issueId?: InputMaybe<OrderByEnum>;
  mimeType?: InputMaybe<OrderByEnum>;
  size?: InputMaybe<OrderByEnum>;
};

export type WorktrackerIssue = {
  __typename?: 'WorktrackerIssue';
  agentRuns: AgentRunsConnection;
  attachment: WorktrackerAttachmentConnection;
  blockedByEdges: WorktrackerIssueBlockedByConnection;
  blocksEdges: WorktrackerIssueBlockedByConnection;
  children: WorktrackerIssueConnection;
  createdAt: Scalars['String']['output'];
  description: Scalars['String']['output'];
  id: Scalars['String']['output'];
  isArchived: Scalars['Boolean']['output'];
  issueLabel: WorktrackerIssueLabelsConnection;
  issueType?: Maybe<WorktrackerIssuetype>;
  issueTypeId: Scalars['String']['output'];
  module?: Maybe<WorktrackerIssue>;
  moduleId?: Maybe<Scalars['String']['output']>;
  moduleMembers: WorktrackerIssueConnection;
  name: Scalars['String']['output'];
  parent?: Maybe<WorktrackerIssue>;
  parentId?: Maybe<Scalars['String']['output']>;
  presentation: WorktrackerModulepresentationConnection;
  project?: Maybe<WorktrackerProject>;
  projectId: Scalars['String']['output'];
  rank: Scalars['String']['output'];
  sequenceId: Scalars['String']['output'];
  sprint?: Maybe<WorktrackerSprint>;
  sprintId?: Maybe<Scalars['String']['output']>;
  state?: Maybe<WorktrackerState>;
  stateId?: Maybe<Scalars['String']['output']>;
  stateRevision: Scalars['Int']['output'];
  type: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
  workspaceTabOrder: Scalars['Json']['output'];
};


export type WorktrackerIssueAgentRunsArgs = {
  filters?: InputMaybe<AgentRunsFilterInput>;
  orderBy?: InputMaybe<AgentRunsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssueAttachmentArgs = {
  filters?: InputMaybe<WorktrackerAttachmentFilterInput>;
  orderBy?: InputMaybe<WorktrackerAttachmentOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssueBlockedByEdgesArgs = {
  filters?: InputMaybe<WorktrackerIssueBlockedByFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueBlockedByOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssueBlocksEdgesArgs = {
  filters?: InputMaybe<WorktrackerIssueBlockedByFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueBlockedByOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssueChildrenArgs = {
  filters?: InputMaybe<WorktrackerIssueFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssueIssueLabelArgs = {
  filters?: InputMaybe<WorktrackerIssueLabelsFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueLabelsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssueModuleMembersArgs = {
  filters?: InputMaybe<WorktrackerIssueFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssuePresentationArgs = {
  filters?: InputMaybe<WorktrackerModulepresentationFilterInput>;
  orderBy?: InputMaybe<WorktrackerModulepresentationOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerIssueBlockedBy = {
  __typename?: 'WorktrackerIssueBlockedBy';
  blockedIssue?: Maybe<WorktrackerIssue>;
  blockingIssue?: Maybe<WorktrackerIssue>;
  fromIssueId: Scalars['String']['output'];
  id: Scalars['Int']['output'];
  toIssueId: Scalars['String']['output'];
};

export type WorktrackerIssueBlockedByConnection = {
  __typename?: 'WorktrackerIssueBlockedByConnection';
  edges: Array<WorktrackerIssueBlockedByEdge>;
  nodes: Array<WorktrackerIssueBlockedBy>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerIssueBlockedByEdge = {
  __typename?: 'WorktrackerIssueBlockedByEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerIssueBlockedBy;
};

export type WorktrackerIssueBlockedByFilterInput = {
  and?: InputMaybe<Array<WorktrackerIssueBlockedByFilterInput>>;
  fromIssueId?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<IntegerFilterInput>;
  not?: InputMaybe<WorktrackerIssueBlockedByFilterInput>;
  or?: InputMaybe<Array<WorktrackerIssueBlockedByFilterInput>>;
  toIssueId?: InputMaybe<StringFilterInput>;
};

export type WorktrackerIssueBlockedByHavingInput = {
  blockedIssue?: InputMaybe<WorktrackerIssueFilterInput>;
  blockingIssue?: InputMaybe<WorktrackerIssueFilterInput>;
};

export type WorktrackerIssueBlockedByOrderInput = {
  fromIssueId?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  toIssueId?: InputMaybe<OrderByEnum>;
};

export type WorktrackerIssueConnection = {
  __typename?: 'WorktrackerIssueConnection';
  edges: Array<WorktrackerIssueEdge>;
  nodes: Array<WorktrackerIssue>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerIssueEdge = {
  __typename?: 'WorktrackerIssueEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerIssue;
};

export type WorktrackerIssueFilterInput = {
  and?: InputMaybe<Array<WorktrackerIssueFilterInput>>;
  createdAt?: InputMaybe<TextFilterInput>;
  description?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  isArchived?: InputMaybe<BooleanFilterInput>;
  issueTypeId?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerIssueFilterInput>;
  or?: InputMaybe<Array<WorktrackerIssueFilterInput>>;
  parentId?: InputMaybe<StringFilterInput>;
  projectId?: InputMaybe<StringFilterInput>;
  rank?: InputMaybe<StringFilterInput>;
  sequenceId?: InputMaybe<StringFilterInput>;
  sprintId?: InputMaybe<StringFilterInput>;
  stateId?: InputMaybe<StringFilterInput>;
  stateRevision?: InputMaybe<IntegerFilterInput>;
  type?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
  workspaceTabOrder?: InputMaybe<JsonFilterInput>;
};

export type WorktrackerIssueHavingInput = {
  agentRuns?: InputMaybe<AgentRunsFilterInput>;
  attachment?: InputMaybe<WorktrackerAttachmentFilterInput>;
  blockedByEdges?: InputMaybe<WorktrackerIssueBlockedByFilterInput>;
  blocksEdges?: InputMaybe<WorktrackerIssueBlockedByFilterInput>;
  children?: InputMaybe<WorktrackerIssueFilterInput>;
  issueLabel?: InputMaybe<WorktrackerIssueLabelsFilterInput>;
  issueType?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  module?: InputMaybe<WorktrackerIssueFilterInput>;
  moduleMembers?: InputMaybe<WorktrackerIssueFilterInput>;
  parent?: InputMaybe<WorktrackerIssueFilterInput>;
  presentation?: InputMaybe<WorktrackerModulepresentationFilterInput>;
  project?: InputMaybe<WorktrackerProjectFilterInput>;
  sprint?: InputMaybe<WorktrackerSprintFilterInput>;
  state?: InputMaybe<WorktrackerStateFilterInput>;
};

export type WorktrackerIssueLabels = {
  __typename?: 'WorktrackerIssueLabels';
  id: Scalars['Int']['output'];
  issue?: Maybe<WorktrackerIssue>;
  issueId: Scalars['String']['output'];
  label?: Maybe<WorktrackerLabel>;
  labelId: Scalars['String']['output'];
};

export type WorktrackerIssueLabelsConnection = {
  __typename?: 'WorktrackerIssueLabelsConnection';
  edges: Array<WorktrackerIssueLabelsEdge>;
  nodes: Array<WorktrackerIssueLabels>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerIssueLabelsEdge = {
  __typename?: 'WorktrackerIssueLabelsEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerIssueLabels;
};

export type WorktrackerIssueLabelsFilterInput = {
  and?: InputMaybe<Array<WorktrackerIssueLabelsFilterInput>>;
  id?: InputMaybe<IntegerFilterInput>;
  issueId?: InputMaybe<StringFilterInput>;
  labelId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerIssueLabelsFilterInput>;
  or?: InputMaybe<Array<WorktrackerIssueLabelsFilterInput>>;
};

export type WorktrackerIssueLabelsHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
  label?: InputMaybe<WorktrackerLabelFilterInput>;
};

export type WorktrackerIssueLabelsOrderInput = {
  id?: InputMaybe<OrderByEnum>;
  issueId?: InputMaybe<OrderByEnum>;
  labelId?: InputMaybe<OrderByEnum>;
};

export type WorktrackerIssueOrderInput = {
  createdAt?: InputMaybe<OrderByEnum>;
  description?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  isArchived?: InputMaybe<OrderByEnum>;
  issueTypeId?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  parentId?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  rank?: InputMaybe<OrderByEnum>;
  sequenceId?: InputMaybe<OrderByEnum>;
  sprintId?: InputMaybe<OrderByEnum>;
  stateId?: InputMaybe<OrderByEnum>;
  stateRevision?: InputMaybe<OrderByEnum>;
  type?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
  workspaceTabOrder?: InputMaybe<OrderByEnum>;
};

export type WorktrackerIssuetype = {
  __typename?: 'WorktrackerIssuetype';
  color: Scalars['String']['output'];
  createdAt: Scalars['String']['output'];
  id: Scalars['String']['output'];
  isPathfind: Scalars['Boolean']['output'];
  issue: WorktrackerIssueConnection;
  issueTypeTransition: WorktrackerIssuetypetransitionConnection;
  launchBinding: WorktrackerLaunchbindingConnection;
  level: Scalars['String']['output'];
  name: Scalars['String']['output'];
  project?: Maybe<WorktrackerProject>;
  projectId: Scalars['String']['output'];
  sortOrder: Scalars['Int']['output'];
  startStateId?: Maybe<Scalars['String']['output']>;
  state?: Maybe<WorktrackerState>;
  updatedAt: Scalars['String']['output'];
  workflowRevision: Scalars['Int']['output'];
};


export type WorktrackerIssuetypeIssueArgs = {
  filters?: InputMaybe<WorktrackerIssueFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssuetypeIssueTypeTransitionArgs = {
  filters?: InputMaybe<WorktrackerIssuetypetransitionFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssuetypetransitionOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerIssuetypeLaunchBindingArgs = {
  filters?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
  orderBy?: InputMaybe<WorktrackerLaunchbindingOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerIssuetypeBasic = {
  __typename?: 'WorktrackerIssuetypeBasic';
  color: Scalars['String']['output'];
  createdAt: Scalars['String']['output'];
  id: Scalars['String']['output'];
  isPathfind: Scalars['Boolean']['output'];
  level: Scalars['String']['output'];
  name: Scalars['String']['output'];
  projectId: Scalars['String']['output'];
  sortOrder: Scalars['Int']['output'];
  startStateId?: Maybe<Scalars['String']['output']>;
  updatedAt: Scalars['String']['output'];
  workflowRevision: Scalars['Int']['output'];
};

export type WorktrackerIssuetypeConnection = {
  __typename?: 'WorktrackerIssuetypeConnection';
  edges: Array<WorktrackerIssuetypeEdge>;
  nodes: Array<WorktrackerIssuetype>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerIssuetypeEdge = {
  __typename?: 'WorktrackerIssuetypeEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerIssuetype;
};

export type WorktrackerIssuetypeFilterInput = {
  and?: InputMaybe<Array<WorktrackerIssuetypeFilterInput>>;
  color?: InputMaybe<StringFilterInput>;
  createdAt?: InputMaybe<TextFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  isPathfind?: InputMaybe<BooleanFilterInput>;
  level?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  or?: InputMaybe<Array<WorktrackerIssuetypeFilterInput>>;
  projectId?: InputMaybe<StringFilterInput>;
  sortOrder?: InputMaybe<IntegerFilterInput>;
  startStateId?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
  workflowRevision?: InputMaybe<IntegerFilterInput>;
};

export type WorktrackerIssuetypeHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
  issueTypeTransition?: InputMaybe<WorktrackerIssuetypetransitionFilterInput>;
  launchBinding?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
  project?: InputMaybe<WorktrackerProjectFilterInput>;
  state?: InputMaybe<WorktrackerStateFilterInput>;
};

export type WorktrackerIssuetypeInsertInput = {
  color?: InputMaybe<Scalars['String']['input']>;
  level: Scalars['String']['input'];
  name: Scalars['String']['input'];
  projectId: Scalars['String']['input'];
};

export type WorktrackerIssuetypeOrderInput = {
  color?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  isPathfind?: InputMaybe<OrderByEnum>;
  level?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  sortOrder?: InputMaybe<OrderByEnum>;
  startStateId?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
  workflowRevision?: InputMaybe<OrderByEnum>;
};

export type WorktrackerIssuetypetransition = {
  __typename?: 'WorktrackerIssuetypetransition';
  agentAllowed: Scalars['Boolean']['output'];
  fromState?: Maybe<WorktrackerState>;
  fromStateId: Scalars['String']['output'];
  handoff: Scalars['Boolean']['output'];
  id: Scalars['Int']['output'];
  issueType?: Maybe<WorktrackerIssuetype>;
  issueTypeId: Scalars['String']['output'];
  toState?: Maybe<WorktrackerState>;
  toStateId: Scalars['String']['output'];
};

export type WorktrackerIssuetypetransitionConnection = {
  __typename?: 'WorktrackerIssuetypetransitionConnection';
  edges: Array<WorktrackerIssuetypetransitionEdge>;
  nodes: Array<WorktrackerIssuetypetransition>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerIssuetypetransitionEdge = {
  __typename?: 'WorktrackerIssuetypetransitionEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerIssuetypetransition;
};

export type WorktrackerIssuetypetransitionFilterInput = {
  agentAllowed?: InputMaybe<BooleanFilterInput>;
  and?: InputMaybe<Array<WorktrackerIssuetypetransitionFilterInput>>;
  fromStateId?: InputMaybe<StringFilterInput>;
  handoff?: InputMaybe<BooleanFilterInput>;
  id?: InputMaybe<IntegerFilterInput>;
  issueTypeId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerIssuetypetransitionFilterInput>;
  or?: InputMaybe<Array<WorktrackerIssuetypetransitionFilterInput>>;
  toStateId?: InputMaybe<StringFilterInput>;
};

export type WorktrackerIssuetypetransitionHavingInput = {
  fromState?: InputMaybe<WorktrackerStateFilterInput>;
  issueType?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  toState?: InputMaybe<WorktrackerStateFilterInput>;
};

export type WorktrackerIssuetypetransitionOrderInput = {
  agentAllowed?: InputMaybe<OrderByEnum>;
  fromStateId?: InputMaybe<OrderByEnum>;
  handoff?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  issueTypeId?: InputMaybe<OrderByEnum>;
  toStateId?: InputMaybe<OrderByEnum>;
};

export type WorktrackerLabel = {
  __typename?: 'WorktrackerLabel';
  color: Scalars['String']['output'];
  id: Scalars['String']['output'];
  issueLabel: WorktrackerIssueLabelsConnection;
  name: Scalars['String']['output'];
  project?: Maybe<WorktrackerProject>;
  projectId: Scalars['String']['output'];
};


export type WorktrackerLabelIssueLabelArgs = {
  filters?: InputMaybe<WorktrackerIssueLabelsFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueLabelsOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerLabelConnection = {
  __typename?: 'WorktrackerLabelConnection';
  edges: Array<WorktrackerLabelEdge>;
  nodes: Array<WorktrackerLabel>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerLabelEdge = {
  __typename?: 'WorktrackerLabelEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerLabel;
};

export type WorktrackerLabelFilterInput = {
  and?: InputMaybe<Array<WorktrackerLabelFilterInput>>;
  color?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerLabelFilterInput>;
  or?: InputMaybe<Array<WorktrackerLabelFilterInput>>;
  projectId?: InputMaybe<StringFilterInput>;
};

export type WorktrackerLabelHavingInput = {
  issueLabel?: InputMaybe<WorktrackerIssueLabelsFilterInput>;
  project?: InputMaybe<WorktrackerProjectFilterInput>;
};

export type WorktrackerLabelOrderInput = {
  color?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
};

export type WorktrackerLaunchbinding = {
  __typename?: 'WorktrackerLaunchbinding';
  agentModel?: Maybe<WorktrackerAgentmodel>;
  autoStart: Scalars['Boolean']['output'];
  createdAt: Scalars['String']['output'];
  id: Scalars['Int']['output'];
  issueType?: Maybe<WorktrackerIssuetype>;
  issueTypeId: Scalars['String']['output'];
  modelId?: Maybe<Scalars['String']['output']>;
  pipeline?: Maybe<Scalars['Json']['output']>;
  profile?: Maybe<Scalars['String']['output']>;
  prompt: Scalars['String']['output'];
  reasoningId?: Maybe<Scalars['String']['output']>;
  reasoningLevel?: Maybe<WorktrackerReasoninglevel>;
  requiredSkills: Scalars['Json']['output'];
  stageSkills: Array<Scalars['String']['output']>;
  state?: Maybe<WorktrackerState>;
  stateId: Scalars['String']['output'];
  subtreeRunEnabled: Scalars['Boolean']['output'];
  updatedAt: Scalars['String']['output'];
};

export type WorktrackerLaunchbindingConnection = {
  __typename?: 'WorktrackerLaunchbindingConnection';
  edges: Array<WorktrackerLaunchbindingEdge>;
  nodes: Array<WorktrackerLaunchbinding>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerLaunchbindingEdge = {
  __typename?: 'WorktrackerLaunchbindingEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerLaunchbinding;
};

export type WorktrackerLaunchbindingFilterInput = {
  and?: InputMaybe<Array<WorktrackerLaunchbindingFilterInput>>;
  autoStart?: InputMaybe<BooleanFilterInput>;
  createdAt?: InputMaybe<TextFilterInput>;
  id?: InputMaybe<IntegerFilterInput>;
  issueTypeId?: InputMaybe<StringFilterInput>;
  modelId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
  or?: InputMaybe<Array<WorktrackerLaunchbindingFilterInput>>;
  pipeline?: InputMaybe<JsonFilterInput>;
  profile?: InputMaybe<StringFilterInput>;
  prompt?: InputMaybe<StringFilterInput>;
  reasoningId?: InputMaybe<StringFilterInput>;
  requiredSkills?: InputMaybe<JsonFilterInput>;
  stageSkills?: InputMaybe<JsonFilterInput>;
  stateId?: InputMaybe<StringFilterInput>;
  subtreeRunEnabled?: InputMaybe<BooleanFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type WorktrackerLaunchbindingHavingInput = {
  agentModel?: InputMaybe<WorktrackerAgentmodelFilterInput>;
  issueType?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  reasoningLevel?: InputMaybe<WorktrackerReasoninglevelFilterInput>;
  state?: InputMaybe<WorktrackerStateFilterInput>;
};

export type WorktrackerLaunchbindingOrderInput = {
  autoStart?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  issueTypeId?: InputMaybe<OrderByEnum>;
  modelId?: InputMaybe<OrderByEnum>;
  pipeline?: InputMaybe<OrderByEnum>;
  profile?: InputMaybe<OrderByEnum>;
  prompt?: InputMaybe<OrderByEnum>;
  reasoningId?: InputMaybe<OrderByEnum>;
  requiredSkills?: InputMaybe<OrderByEnum>;
  stageSkills?: InputMaybe<OrderByEnum>;
  stateId?: InputMaybe<OrderByEnum>;
  subtreeRunEnabled?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type WorktrackerModulepresentation = {
  __typename?: 'WorktrackerModulepresentation';
  module?: Maybe<WorktrackerIssue>;
  moduleId: Scalars['String']['output'];
  rank: Scalars['String']['output'];
  tabHidden: Scalars['Boolean']['output'];
};

export type WorktrackerModulepresentationConnection = {
  __typename?: 'WorktrackerModulepresentationConnection';
  edges: Array<WorktrackerModulepresentationEdge>;
  nodes: Array<WorktrackerModulepresentation>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerModulepresentationEdge = {
  __typename?: 'WorktrackerModulepresentationEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerModulepresentation;
};

export type WorktrackerModulepresentationFilterInput = {
  and?: InputMaybe<Array<WorktrackerModulepresentationFilterInput>>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerModulepresentationFilterInput>;
  or?: InputMaybe<Array<WorktrackerModulepresentationFilterInput>>;
  rank?: InputMaybe<StringFilterInput>;
  tabHidden?: InputMaybe<BooleanFilterInput>;
};

export type WorktrackerModulepresentationHavingInput = {
  module?: InputMaybe<WorktrackerIssueFilterInput>;
};

export type WorktrackerModulepresentationOrderInput = {
  moduleId?: InputMaybe<OrderByEnum>;
  rank?: InputMaybe<OrderByEnum>;
  tabHidden?: InputMaybe<OrderByEnum>;
};

export type WorktrackerProject = {
  __typename?: 'WorktrackerProject';
  createdAt: Scalars['String']['output'];
  description: Scalars['String']['output'];
  id: Scalars['String']['output'];
  issue: WorktrackerIssueConnection;
  issueType: WorktrackerIssuetypeConnection;
  label: WorktrackerLabelConnection;
  name: Scalars['String']['output'];
  onboardingRequired: Scalars['Boolean']['output'];
  seqCounter: Scalars['Int']['output'];
  slug: Scalars['String']['output'];
  sprints: WorktrackerSprintConnection;
  state: WorktrackerStateConnection;
  stateRevision: Scalars['Int']['output'];
  updatedAt: Scalars['String']['output'];
};


export type WorktrackerProjectIssueArgs = {
  filters?: InputMaybe<WorktrackerIssueFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerProjectIssueTypeArgs = {
  filters?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssuetypeOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerProjectLabelArgs = {
  filters?: InputMaybe<WorktrackerLabelFilterInput>;
  orderBy?: InputMaybe<WorktrackerLabelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerProjectSprintsArgs = {
  filters?: InputMaybe<WorktrackerSprintFilterInput>;
  orderBy?: InputMaybe<WorktrackerSprintOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerProjectStateArgs = {
  filters?: InputMaybe<WorktrackerStateFilterInput>;
  orderBy?: InputMaybe<WorktrackerStateOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerProjectConnection = {
  __typename?: 'WorktrackerProjectConnection';
  edges: Array<WorktrackerProjectEdge>;
  nodes: Array<WorktrackerProject>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerProjectEdge = {
  __typename?: 'WorktrackerProjectEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerProject;
};

export type WorktrackerProjectFilterInput = {
  and?: InputMaybe<Array<WorktrackerProjectFilterInput>>;
  createdAt?: InputMaybe<TextFilterInput>;
  description?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerProjectFilterInput>;
  onboardingRequired?: InputMaybe<BooleanFilterInput>;
  or?: InputMaybe<Array<WorktrackerProjectFilterInput>>;
  seqCounter?: InputMaybe<IntegerFilterInput>;
  slug?: InputMaybe<StringFilterInput>;
  stateRevision?: InputMaybe<IntegerFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type WorktrackerProjectHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
  issueType?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  label?: InputMaybe<WorktrackerLabelFilterInput>;
  sprints?: InputMaybe<WorktrackerSprintFilterInput>;
  state?: InputMaybe<WorktrackerStateFilterInput>;
};

export type WorktrackerProjectOrderInput = {
  createdAt?: InputMaybe<OrderByEnum>;
  description?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  onboardingRequired?: InputMaybe<OrderByEnum>;
  seqCounter?: InputMaybe<OrderByEnum>;
  slug?: InputMaybe<OrderByEnum>;
  stateRevision?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type WorktrackerProvider = {
  __typename?: 'WorktrackerProvider';
  activated: Scalars['Boolean']['output'];
  agentModel: WorktrackerAgentmodelConnection;
  id: Scalars['String']['output'];
  slug: Scalars['String']['output'];
  supportsUnattended: Scalars['Boolean']['output'];
};


export type WorktrackerProviderAgentModelArgs = {
  filters?: InputMaybe<WorktrackerAgentmodelFilterInput>;
  orderBy?: InputMaybe<WorktrackerAgentmodelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerProviderConnection = {
  __typename?: 'WorktrackerProviderConnection';
  edges: Array<WorktrackerProviderEdge>;
  nodes: Array<WorktrackerProvider>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerProviderEdge = {
  __typename?: 'WorktrackerProviderEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerProvider;
};

export type WorktrackerProviderFilterInput = {
  activated?: InputMaybe<BooleanFilterInput>;
  and?: InputMaybe<Array<WorktrackerProviderFilterInput>>;
  id?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerProviderFilterInput>;
  or?: InputMaybe<Array<WorktrackerProviderFilterInput>>;
  slug?: InputMaybe<StringFilterInput>;
  supportsUnattended?: InputMaybe<BooleanFilterInput>;
};

export type WorktrackerProviderHavingInput = {
  agentModel?: InputMaybe<WorktrackerAgentmodelFilterInput>;
};

export type WorktrackerProviderOrderInput = {
  activated?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  slug?: InputMaybe<OrderByEnum>;
  supportsUnattended?: InputMaybe<OrderByEnum>;
};

export type WorktrackerReasoninglevel = {
  __typename?: 'WorktrackerReasoninglevel';
  agentModelReasoningLevel: WorktrackerAgentmodelreasoninglevelConnection;
  id: Scalars['String']['output'];
  launchBinding: WorktrackerLaunchbindingConnection;
  name: Scalars['String']['output'];
};


export type WorktrackerReasoninglevelAgentModelReasoningLevelArgs = {
  filters?: InputMaybe<WorktrackerAgentmodelreasoninglevelFilterInput>;
  orderBy?: InputMaybe<WorktrackerAgentmodelreasoninglevelOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerReasoninglevelLaunchBindingArgs = {
  filters?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
  orderBy?: InputMaybe<WorktrackerLaunchbindingOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerReasoninglevelConnection = {
  __typename?: 'WorktrackerReasoninglevelConnection';
  edges: Array<WorktrackerReasoninglevelEdge>;
  nodes: Array<WorktrackerReasoninglevel>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerReasoninglevelEdge = {
  __typename?: 'WorktrackerReasoninglevelEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerReasoninglevel;
};

export type WorktrackerReasoninglevelFilterInput = {
  and?: InputMaybe<Array<WorktrackerReasoninglevelFilterInput>>;
  id?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerReasoninglevelFilterInput>;
  or?: InputMaybe<Array<WorktrackerReasoninglevelFilterInput>>;
};

export type WorktrackerReasoninglevelHavingInput = {
  agentModelReasoningLevel?: InputMaybe<WorktrackerAgentmodelreasoninglevelFilterInput>;
  launchBinding?: InputMaybe<WorktrackerLaunchbindingFilterInput>;
};

export type WorktrackerReasoninglevelOrderInput = {
  id?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
};

export type WorktrackerSprint = {
  __typename?: 'WorktrackerSprint';
  createdAt: Scalars['String']['output'];
  goals: WorktrackerSprintGoalConnection;
  goalsRevisedAt?: Maybe<Scalars['String']['output']>;
  id: Scalars['String']['output'];
  issues: WorktrackerIssueConnection;
  name: Scalars['String']['output'];
  project?: Maybe<WorktrackerProject>;
  projectId: Scalars['String']['output'];
  rank: Scalars['String']['output'];
  status: Scalars['String']['output'];
  suggestionRun?: Maybe<AgentRuns>;
  suggestionRunId?: Maybe<Scalars['String']['output']>;
  suggestions: WorktrackerSprintSuggestionConnection;
  updatedAt: Scalars['String']['output'];
};


export type WorktrackerSprintGoalsArgs = {
  filters?: InputMaybe<WorktrackerSprintGoalFilterInput>;
  orderBy?: InputMaybe<WorktrackerSprintGoalOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerSprintIssuesArgs = {
  filters?: InputMaybe<WorktrackerIssueFilterInput>;
  orderBy?: InputMaybe<WorktrackerIssueOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};


export type WorktrackerSprintSuggestionsArgs = {
  filters?: InputMaybe<WorktrackerSprintSuggestionFilterInput>;
  orderBy?: InputMaybe<WorktrackerSprintSuggestionOrderInput>;
  pagination?: InputMaybe<PaginationInput>;
};

export type WorktrackerSprintConnection = {
  __typename?: 'WorktrackerSprintConnection';
  edges: Array<WorktrackerSprintEdge>;
  nodes: Array<WorktrackerSprint>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerSprintEdge = {
  __typename?: 'WorktrackerSprintEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerSprint;
};

export type WorktrackerSprintFilterInput = {
  and?: InputMaybe<Array<WorktrackerSprintFilterInput>>;
  createdAt?: InputMaybe<TextFilterInput>;
  goalsRevisedAt?: InputMaybe<TextFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerSprintFilterInput>;
  or?: InputMaybe<Array<WorktrackerSprintFilterInput>>;
  projectId?: InputMaybe<StringFilterInput>;
  rank?: InputMaybe<StringFilterInput>;
  status?: InputMaybe<StringFilterInput>;
  suggestionRunId?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type WorktrackerSprintGoal = {
  __typename?: 'WorktrackerSprintGoal';
  createdAt: Scalars['String']['output'];
  id: Scalars['String']['output'];
  position: Scalars['Int']['output'];
  sprint?: Maybe<WorktrackerSprint>;
  sprintId: Scalars['String']['output'];
  text: Scalars['String']['output'];
  updatedAt: Scalars['String']['output'];
};

export type WorktrackerSprintGoalConnection = {
  __typename?: 'WorktrackerSprintGoalConnection';
  edges: Array<WorktrackerSprintGoalEdge>;
  nodes: Array<WorktrackerSprintGoal>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerSprintGoalEdge = {
  __typename?: 'WorktrackerSprintGoalEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerSprintGoal;
};

export type WorktrackerSprintGoalFilterInput = {
  and?: InputMaybe<Array<WorktrackerSprintGoalFilterInput>>;
  createdAt?: InputMaybe<TextFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerSprintGoalFilterInput>;
  or?: InputMaybe<Array<WorktrackerSprintGoalFilterInput>>;
  position?: InputMaybe<IntegerFilterInput>;
  sprintId?: InputMaybe<StringFilterInput>;
  text?: InputMaybe<StringFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type WorktrackerSprintGoalHavingInput = {
  sprint?: InputMaybe<WorktrackerSprintFilterInput>;
};

export type WorktrackerSprintGoalOrderInput = {
  createdAt?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  position?: InputMaybe<OrderByEnum>;
  sprintId?: InputMaybe<OrderByEnum>;
  text?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type WorktrackerSprintHavingInput = {
  goals?: InputMaybe<WorktrackerSprintGoalFilterInput>;
  issues?: InputMaybe<WorktrackerIssueFilterInput>;
  project?: InputMaybe<WorktrackerProjectFilterInput>;
  suggestionRun?: InputMaybe<AgentRunsFilterInput>;
  suggestions?: InputMaybe<WorktrackerSprintSuggestionFilterInput>;
};

export type WorktrackerSprintInsertInput = {
  name: Scalars['String']['input'];
  projectId: Scalars['String']['input'];
};

export type WorktrackerSprintOrderInput = {
  createdAt?: InputMaybe<OrderByEnum>;
  goalsRevisedAt?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  rank?: InputMaybe<OrderByEnum>;
  status?: InputMaybe<OrderByEnum>;
  suggestionRunId?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type WorktrackerSprintSuggestion = {
  __typename?: 'WorktrackerSprintSuggestion';
  createdAt: Scalars['String']['output'];
  goal?: Maybe<WorktrackerSprintGoal>;
  goalId: Scalars['String']['output'];
  id: Scalars['String']['output'];
  issue?: Maybe<WorktrackerIssue>;
  issueId?: Maybe<Scalars['String']['output']>;
  proposedEpicId?: Maybe<Scalars['String']['output']>;
  proposedName?: Maybe<Scalars['String']['output']>;
  reason: Scalars['String']['output'];
  runId: Scalars['String']['output'];
  sprint?: Maybe<WorktrackerSprint>;
  sprintId: Scalars['String']['output'];
  status: Scalars['String']['output'];
};

export type WorktrackerSprintSuggestionConnection = {
  __typename?: 'WorktrackerSprintSuggestionConnection';
  edges: Array<WorktrackerSprintSuggestionEdge>;
  nodes: Array<WorktrackerSprintSuggestion>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerSprintSuggestionEdge = {
  __typename?: 'WorktrackerSprintSuggestionEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerSprintSuggestion;
};

export type WorktrackerSprintSuggestionFilterInput = {
  and?: InputMaybe<Array<WorktrackerSprintSuggestionFilterInput>>;
  createdAt?: InputMaybe<TextFilterInput>;
  goalId?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  issueId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerSprintSuggestionFilterInput>;
  or?: InputMaybe<Array<WorktrackerSprintSuggestionFilterInput>>;
  proposedEpicId?: InputMaybe<StringFilterInput>;
  proposedName?: InputMaybe<StringFilterInput>;
  reason?: InputMaybe<StringFilterInput>;
  runId?: InputMaybe<StringFilterInput>;
  sprintId?: InputMaybe<StringFilterInput>;
  status?: InputMaybe<StringFilterInput>;
};

export type WorktrackerSprintSuggestionHavingInput = {
  goal?: InputMaybe<WorktrackerSprintGoalFilterInput>;
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
  sprint?: InputMaybe<WorktrackerSprintFilterInput>;
};

export type WorktrackerSprintSuggestionOrderInput = {
  createdAt?: InputMaybe<OrderByEnum>;
  goalId?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  issueId?: InputMaybe<OrderByEnum>;
  proposedEpicId?: InputMaybe<OrderByEnum>;
  proposedName?: InputMaybe<OrderByEnum>;
  reason?: InputMaybe<OrderByEnum>;
  runId?: InputMaybe<OrderByEnum>;
  sprintId?: InputMaybe<OrderByEnum>;
  status?: InputMaybe<OrderByEnum>;
};

export type WorktrackerState = {
  __typename?: 'WorktrackerState';
  color: Scalars['String']['output'];
  createdAt: Scalars['String']['output'];
  group: Scalars['String']['output'];
  id: Scalars['String']['output'];
  isProtected: Scalars['Boolean']['output'];
  name: Scalars['String']['output'];
  project?: Maybe<WorktrackerProject>;
  projectId: Scalars['String']['output'];
  sortOrder: Scalars['Int']['output'];
  updatedAt: Scalars['String']['output'];
};

export type WorktrackerStateConnection = {
  __typename?: 'WorktrackerStateConnection';
  edges: Array<WorktrackerStateEdge>;
  nodes: Array<WorktrackerState>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerStateEdge = {
  __typename?: 'WorktrackerStateEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerState;
};

export type WorktrackerStateFilterInput = {
  and?: InputMaybe<Array<WorktrackerStateFilterInput>>;
  color?: InputMaybe<StringFilterInput>;
  createdAt?: InputMaybe<TextFilterInput>;
  group?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  isProtected?: InputMaybe<BooleanFilterInput>;
  name?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerStateFilterInput>;
  or?: InputMaybe<Array<WorktrackerStateFilterInput>>;
  projectId?: InputMaybe<StringFilterInput>;
  sortOrder?: InputMaybe<IntegerFilterInput>;
  updatedAt?: InputMaybe<TextFilterInput>;
};

export type WorktrackerStateHavingInput = {
  project?: InputMaybe<WorktrackerProjectFilterInput>;
};

export type WorktrackerStateOrderInput = {
  color?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  group?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  isProtected?: InputMaybe<OrderByEnum>;
  name?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  sortOrder?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
};

export type WorktrackerTicketHistory = {
  __typename?: 'WorktrackerTicketHistory';
  field: Scalars['String']['output'];
  id: Scalars['String']['output'];
  issueId: Scalars['String']['output'];
  kind: Scalars['String']['output'];
  occurredAt: Scalars['String']['output'];
  projectId: Scalars['String']['output'];
  replacedMacId?: Maybe<Scalars['String']['output']>;
  replacedMacName?: Maybe<Scalars['String']['output']>;
  replacedPersonLabel?: Maybe<Scalars['String']['output']>;
  replacedValue: Scalars['Json']['output'];
  winningMacId?: Maybe<Scalars['String']['output']>;
  winningMacName?: Maybe<Scalars['String']['output']>;
  winningPersonLabel?: Maybe<Scalars['String']['output']>;
  winningValue: Scalars['Json']['output'];
};

export type WorktrackerTicketHistoryConnection = {
  __typename?: 'WorktrackerTicketHistoryConnection';
  edges: Array<WorktrackerTicketHistoryEdge>;
  nodes: Array<WorktrackerTicketHistory>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerTicketHistoryEdge = {
  __typename?: 'WorktrackerTicketHistoryEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerTicketHistory;
};

export type WorktrackerTicketHistoryFilterInput = {
  and?: InputMaybe<Array<WorktrackerTicketHistoryFilterInput>>;
  field?: InputMaybe<StringFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  issueId?: InputMaybe<StringFilterInput>;
  kind?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerTicketHistoryFilterInput>;
  occurredAt?: InputMaybe<StringFilterInput>;
  or?: InputMaybe<Array<WorktrackerTicketHistoryFilterInput>>;
  projectId?: InputMaybe<StringFilterInput>;
  replacedMacId?: InputMaybe<StringFilterInput>;
  replacedMacName?: InputMaybe<StringFilterInput>;
  replacedPersonLabel?: InputMaybe<StringFilterInput>;
  replacedValue?: InputMaybe<JsonFilterInput>;
  winningMacId?: InputMaybe<StringFilterInput>;
  winningMacName?: InputMaybe<StringFilterInput>;
  winningPersonLabel?: InputMaybe<StringFilterInput>;
  winningValue?: InputMaybe<JsonFilterInput>;
};

export type WorktrackerTicketHistoryHavingInput = {
  _?: InputMaybe<Scalars['Boolean']['input']>;
};

export type WorktrackerTicketHistoryOrderInput = {
  field?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  issueId?: InputMaybe<OrderByEnum>;
  kind?: InputMaybe<OrderByEnum>;
  occurredAt?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  replacedMacId?: InputMaybe<OrderByEnum>;
  replacedMacName?: InputMaybe<OrderByEnum>;
  replacedPersonLabel?: InputMaybe<OrderByEnum>;
  replacedValue?: InputMaybe<OrderByEnum>;
  winningMacId?: InputMaybe<OrderByEnum>;
  winningMacName?: InputMaybe<OrderByEnum>;
  winningPersonLabel?: InputMaybe<OrderByEnum>;
  winningValue?: InputMaybe<OrderByEnum>;
};

export type WorktrackerTransitionoccurrence = {
  __typename?: 'WorktrackerTransitionoccurrence';
  committedAt: Scalars['String']['output'];
  destinationAutoStart: Scalars['Boolean']['output'];
  fromGroup: Scalars['String']['output'];
  fromState?: Maybe<WorktrackerState>;
  fromStateId: Scalars['String']['output'];
  handoff: Scalars['Boolean']['output'];
  issue?: Maybe<WorktrackerIssue>;
  issueId: Scalars['String']['output'];
  issueType?: Maybe<WorktrackerIssuetype>;
  issueTypeId: Scalars['String']['output'];
  occurrenceId: Scalars['String']['output'];
  origin: Scalars['String']['output'];
  project?: Maybe<WorktrackerProject>;
  projectId: Scalars['String']['output'];
  runNowDecisionId?: Maybe<Scalars['String']['output']>;
  toGroup: Scalars['String']['output'];
  toState?: Maybe<WorktrackerState>;
  toStateId: Scalars['String']['output'];
  version: Scalars['Int']['output'];
  workItemRevision: Scalars['Int']['output'];
  workflowRevision: Scalars['Int']['output'];
};

export type WorktrackerTransitionoccurrenceConnection = {
  __typename?: 'WorktrackerTransitionoccurrenceConnection';
  edges: Array<WorktrackerTransitionoccurrenceEdge>;
  nodes: Array<WorktrackerTransitionoccurrence>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktrackerTransitionoccurrenceEdge = {
  __typename?: 'WorktrackerTransitionoccurrenceEdge';
  cursor: Scalars['String']['output'];
  node: WorktrackerTransitionoccurrence;
};

export type WorktrackerTransitionoccurrenceFilterInput = {
  and?: InputMaybe<Array<WorktrackerTransitionoccurrenceFilterInput>>;
  committedAt?: InputMaybe<TextFilterInput>;
  destinationAutoStart?: InputMaybe<BooleanFilterInput>;
  fromGroup?: InputMaybe<StringFilterInput>;
  fromStateId?: InputMaybe<StringFilterInput>;
  handoff?: InputMaybe<BooleanFilterInput>;
  issueId?: InputMaybe<StringFilterInput>;
  issueTypeId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktrackerTransitionoccurrenceFilterInput>;
  occurrenceId?: InputMaybe<StringFilterInput>;
  or?: InputMaybe<Array<WorktrackerTransitionoccurrenceFilterInput>>;
  origin?: InputMaybe<StringFilterInput>;
  projectId?: InputMaybe<StringFilterInput>;
  runNowDecisionId?: InputMaybe<StringFilterInput>;
  toGroup?: InputMaybe<StringFilterInput>;
  toStateId?: InputMaybe<StringFilterInput>;
  version?: InputMaybe<IntegerFilterInput>;
  workItemRevision?: InputMaybe<IntegerFilterInput>;
  workflowRevision?: InputMaybe<IntegerFilterInput>;
};

export type WorktrackerTransitionoccurrenceHavingInput = {
  fromState?: InputMaybe<WorktrackerStateFilterInput>;
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
  issueType?: InputMaybe<WorktrackerIssuetypeFilterInput>;
  project?: InputMaybe<WorktrackerProjectFilterInput>;
  toState?: InputMaybe<WorktrackerStateFilterInput>;
};

export type WorktrackerTransitionoccurrenceOrderInput = {
  committedAt?: InputMaybe<OrderByEnum>;
  destinationAutoStart?: InputMaybe<OrderByEnum>;
  fromGroup?: InputMaybe<OrderByEnum>;
  fromStateId?: InputMaybe<OrderByEnum>;
  handoff?: InputMaybe<OrderByEnum>;
  issueId?: InputMaybe<OrderByEnum>;
  issueTypeId?: InputMaybe<OrderByEnum>;
  occurrenceId?: InputMaybe<OrderByEnum>;
  origin?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  runNowDecisionId?: InputMaybe<OrderByEnum>;
  toGroup?: InputMaybe<OrderByEnum>;
  toStateId?: InputMaybe<OrderByEnum>;
  version?: InputMaybe<OrderByEnum>;
  workItemRevision?: InputMaybe<OrderByEnum>;
  workflowRevision?: InputMaybe<OrderByEnum>;
};

export type WorktreeChangesView = {
  __typename?: 'WorktreeChangesView';
  base_commit: Scalars['String']['output'];
  clean: Scalars['Boolean']['output'];
  cleanup: WorktreeCleanupStatusView;
  closure_failure?: Maybe<WorkItemClosureFailureView>;
  committed_count: Scalars['Int']['output'];
  deletions: Scalars['Int']['output'];
  dirty: Scalars['Boolean']['output'];
  files: Array<ChangedFile>;
  insertions: Scalars['Int']['output'];
  is_shared: Scalars['Boolean']['output'];
  pull_request: PullRequestStatusView;
  pull_request_creation_eligible: Scalars['Boolean']['output'];
  pull_request_url?: Maybe<Scalars['String']['output']>;
  task_id: Scalars['String']['output'];
  top_level_task_id: Scalars['String']['output'];
  truncated: Scalars['Boolean']['output'];
  unpushed_count: Scalars['Int']['output'];
  work_item_done: Scalars['Boolean']['output'];
};

export type WorktreeCleanupStatusView = {
  __typename?: 'WorktreeCleanupStatusView';
  blocker?: Maybe<Scalars['String']['output']>;
  eligible: Scalars['Boolean']['output'];
  reason?: Maybe<Scalars['String']['output']>;
};

export type WorktreeDiscardResult = {
  __typename?: 'WorktreeDiscardResult';
  branch?: Maybe<Scalars['String']['output']>;
  reason?: Maybe<Scalars['String']['output']>;
  removed: Scalars['Boolean']['output'];
  status: WorktreeStatusView;
  task_id: Scalars['String']['output'];
  top_level_task_id: Scalars['String']['output'];
};

export type WorktreeMergePath = {
  __typename?: 'WorktreeMergePath';
  path: Scalars['String']['output'];
};

export type WorktreeMergePreviewView = {
  __typename?: 'WorktreeMergePreviewView';
  blocker?: Maybe<Scalars['String']['output']>;
  confirmation_token?: Maybe<Scalars['String']['output']>;
  destination_branch?: Maybe<Scalars['String']['output']>;
  destination_checkout?: Maybe<Scalars['String']['output']>;
  destination_checkout_identity?: Maybe<Scalars['String']['output']>;
  destination_commit?: Maybe<Scalars['String']['output']>;
  destinations: Array<LocalMergeDestinationView>;
  ready: Scalars['Boolean']['output'];
  reason?: Maybe<Scalars['String']['output']>;
  requires_destination_selection: Scalars['Boolean']['output'];
  source_branch: Scalars['String']['output'];
  source_commit?: Maybe<Scalars['String']['output']>;
};

export type WorktreeMergeResult = {
  __typename?: 'WorktreeMergeResult';
  blocker?: Maybe<Scalars['String']['output']>;
  destination_branch: Scalars['String']['output'];
  destination_checkout: Scalars['String']['output'];
  destination_commit: Scalars['String']['output'];
  operation_id: Scalars['String']['output'];
  outcome: Scalars['String']['output'];
  reason?: Maybe<Scalars['String']['output']>;
  source_branch: Scalars['String']['output'];
  source_commit: Scalars['String']['output'];
  unmerged_paths: Array<WorktreeMergePath>;
};

export type WorktreeStatusView = {
  __typename?: 'WorktreeStatusView';
  adopted_from_t3: Scalars['Boolean']['output'];
  ahead?: Maybe<Scalars['Int']['output']>;
  base_branch?: Maybe<Scalars['String']['output']>;
  base_commit?: Maybe<Scalars['String']['output']>;
  behind?: Maybe<Scalars['Int']['output']>;
  branch?: Maybe<Scalars['String']['output']>;
  checkout_present?: Maybe<Scalars['Boolean']['output']>;
  clean?: Maybe<Scalars['Boolean']['output']>;
  conflict?: Maybe<Scalars['Boolean']['output']>;
  dirty?: Maybe<Scalars['Boolean']['output']>;
  ephemeral: Scalars['Boolean']['output'];
  is_shared: Scalars['Boolean']['output'];
  kind: Scalars['String']['output'];
  path?: Maybe<Scalars['String']['output']>;
  reason?: Maybe<Scalars['String']['output']>;
  state?: Maybe<Scalars['String']['output']>;
  task_id: Scalars['String']['output'];
  top_level_task_id: Scalars['String']['output'];
};

export type Worktrees = {
  __typename?: 'Worktrees';
  baseBranch: Scalars['String']['output'];
  baseCommit: Scalars['String']['output'];
  branch: Scalars['String']['output'];
  createdAt: Scalars['String']['output'];
  ephemeral: Scalars['Boolean']['output'];
  id: Scalars['String']['output'];
  issue?: Maybe<WorktrackerIssue>;
  moduleId?: Maybe<Scalars['String']['output']>;
  path: Scalars['String']['output'];
  project?: Maybe<WorktrackerProject>;
  projectId?: Maybe<Scalars['String']['output']>;
  pullRequestUrl?: Maybe<Scalars['String']['output']>;
  repoRoot: Scalars['String']['output'];
  status: Scalars['String']['output'];
  taskId: Scalars['String']['output'];
  ticketSeq?: Maybe<Scalars['Int']['output']>;
  updatedAt: Scalars['String']['output'];
  workspaceSlug?: Maybe<Scalars['String']['output']>;
};

export type WorktreesConnection = {
  __typename?: 'WorktreesConnection';
  edges: Array<WorktreesEdge>;
  nodes: Array<Worktrees>;
  pageInfo: PageInfo;
  paginationInfo?: Maybe<PaginationInfo>;
};

export type WorktreesEdge = {
  __typename?: 'WorktreesEdge';
  cursor: Scalars['String']['output'];
  node: Worktrees;
};

export type WorktreesFilterInput = {
  and?: InputMaybe<Array<WorktreesFilterInput>>;
  baseBranch?: InputMaybe<StringFilterInput>;
  baseCommit?: InputMaybe<StringFilterInput>;
  branch?: InputMaybe<StringFilterInput>;
  createdAt?: InputMaybe<StringFilterInput>;
  ephemeral?: InputMaybe<BooleanFilterInput>;
  id?: InputMaybe<StringFilterInput>;
  moduleId?: InputMaybe<StringFilterInput>;
  not?: InputMaybe<WorktreesFilterInput>;
  or?: InputMaybe<Array<WorktreesFilterInput>>;
  path?: InputMaybe<StringFilterInput>;
  projectId?: InputMaybe<StringFilterInput>;
  pullRequestUrl?: InputMaybe<StringFilterInput>;
  repoRoot?: InputMaybe<StringFilterInput>;
  status?: InputMaybe<StringFilterInput>;
  taskId?: InputMaybe<StringFilterInput>;
  ticketSeq?: InputMaybe<IntegerFilterInput>;
  updatedAt?: InputMaybe<StringFilterInput>;
  workspaceSlug?: InputMaybe<StringFilterInput>;
};

export type WorktreesHavingInput = {
  issue?: InputMaybe<WorktrackerIssueFilterInput>;
  project?: InputMaybe<WorktrackerProjectFilterInput>;
};

export type WorktreesOrderInput = {
  baseBranch?: InputMaybe<OrderByEnum>;
  baseCommit?: InputMaybe<OrderByEnum>;
  branch?: InputMaybe<OrderByEnum>;
  createdAt?: InputMaybe<OrderByEnum>;
  ephemeral?: InputMaybe<OrderByEnum>;
  id?: InputMaybe<OrderByEnum>;
  moduleId?: InputMaybe<OrderByEnum>;
  path?: InputMaybe<OrderByEnum>;
  projectId?: InputMaybe<OrderByEnum>;
  pullRequestUrl?: InputMaybe<OrderByEnum>;
  repoRoot?: InputMaybe<OrderByEnum>;
  status?: InputMaybe<OrderByEnum>;
  taskId?: InputMaybe<OrderByEnum>;
  ticketSeq?: InputMaybe<OrderByEnum>;
  updatedAt?: InputMaybe<OrderByEnum>;
  workspaceSlug?: InputMaybe<OrderByEnum>;
};
