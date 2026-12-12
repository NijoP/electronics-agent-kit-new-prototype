import { useEffect, useRef, useState, type ClipboardEvent, type DragEvent, type KeyboardEvent } from "react";
import { EmptyState, Pill } from "../design/ui";
import type { AiProposal, AiStep, ProviderView } from "../types";
import type {
  AgentMode,
  ChatAttachment,
  Conversation,
  ConversationMessage,
  OrchestratedTask,
  OrchestratedTaskStatus,
  TimelineEntry,
} from "./chatTypes";

export const LEAD_AGENTS = [
  { id: "lead", label: "Lead / Planning" },
  { id: "schematic", label: "Schematic Engineering" },
  { id: "component_research", label: "Component Research" },
  { id: "requirements", label: "Requirements" },
  { id: "placement", label: "Component Placement" },
  { id: "routing", label: "PCB Routing" },
  { id: "erc_review", label: "ERC Review" },
  { id: "drc_review", label: "DRC Review" },
  { id: "dfm_review", label: "Manufacturing Review" },
] as const;

export const AGENT_MODES: { id: AgentMode; label: string; detail: string }[] = [
  { id: "manual", label: "Propose (manual apply)", detail: "Agent previews changes; you approve and apply every step" },
  { id: "assisted", label: "Assisted", detail: "Each command requires explicit approval" },
  { id: "autonomous", label: "Autonomous (scoped)", detail: "Pre-authorized non-destructive steps only" },
];

export const TASK_TONE_MAP: Record<OrchestratedTaskStatus, "neutral" | "info" | "warn" | "ok" | "bad"> = {
  pending: "neutral",
  running: "info",
  completed: "ok",
  failed: "bad",
  cancelled: "warn",
  interrupted: "warn",
  invalidated: "warn",
  blocked: "warn",
};

function renderFormattedText(text: string) {
  const blocks = text.split(/```/);
  return (
    <div className="ag-chat-formatted">
      {blocks.map((block, idx) => {
        if (idx % 2 === 1) {
          const firstNl = block.indexOf("\n");
          const lang = firstNl > 0 && firstNl < 20 ? block.slice(0, firstNl).trim() : "";
          const code = lang ? block.slice(firstNl + 1) : block;
          return (
            <pre className="ag-chat-code" key={idx} data-lang={lang || undefined}>
              <code>{code.trimEnd()}</code>
            </pre>
          );
        }
        return (
          <div className="ag-chat-prose" key={idx}>
            {block.split("\n").map((line, li) => (
              <p key={li} className={line.trim() === "" ? "ag-chat-blank" : undefined}>
                {line}
              </p>
            ))}
          </div>
        );
      })}
    </div>
  );
}

interface ProposalCardProps {
  proposal: AiProposal;
  projectRevision: number | null;
  stepStates: Record<number, { status: "pending" | "applied" | "rejected" | "error"; opId?: string; message?: string }>;
  onAcceptStep: (step: AiStep) => Promise<void>;
  onRejectStep: (step: AiStep) => Promise<void>;
  onRollbackStep: (stepId: number, opId: string) => Promise<void>;
  busyStepId: number | null;
}

function ProposalCard({
  proposal,
  projectRevision,
  stepStates,
  onAcceptStep,
  onRejectStep,
  onRollbackStep,
  busyStepId,
}: ProposalCardProps) {
  const stale = projectRevision !== null && projectRevision !== proposal.revision;
  return (
    <div className="ag-proposal-card" role="region" aria-label={`Proposal ${proposal.id}`}>
      <header className="ag-proposal-head">
        <strong>Proposed design changes (#{proposal.id})</strong>
        <span className="muted">base r{proposal.revision}</span>
        {stale && <Pill tone="warn">Revision moved (r{projectRevision})</Pill>}
      </header>
      <ul className="ag-proposal-steps">
        {proposal.steps.map((step) => {
          const st = stepStates[step.id] ?? { status: "pending" };
          const isBusy = busyStepId === step.id;
          const cmdType = (step.command as { type?: string }).type ?? "Command";
          return (
            <li key={step.id} className="ag-proposal-step" data-step-id={step.id}>
              <div className="ag-proposal-step-head">
                <code>{cmdType}</code>
                <Pill tone={step.class === "destructive" ? "warn" : "info"}>{step.class}</Pill>
                {st.status === "applied" && <Pill tone="ok">Applied</Pill>}
                {st.status === "rejected" && <Pill tone="neutral">Rejected</Pill>}
                {st.status === "error" && <Pill tone="bad">Rejected by engine</Pill>}
              </div>
              <pre className="ag-proposal-cmd">{JSON.stringify(step.command, null, 2)}</pre>
              <div className="ag-proposal-meta muted">
                <span>
                  Preview: {step.preview.created.length} created · {step.preview.affected.length} affected
                  {step.preview.warnings.length > 0 ? ` · ${step.preview.warnings.length} warning(s)` : ""}
                </span>
                {step.checks_to_run.length > 0 && <span> · Checks: {step.checks_to_run.join(", ")}</span>}
              </div>
              {st.message && <p className={st.status === "error" ? "ag-notice bad" : "ag-notice"}>{st.message}</p>}
              <div className="ag-actions">
                {st.status === "pending" && (
                  <>
                    <button
                      type="button"
                      className="primary"
                      disabled={isBusy}
                      title={isBusy ? "Applying step…" : "Apply this validated step via Engine::execute"}
                      onClick={() => void onAcceptStep(step)}
                    >
                      {isBusy ? "Applying…" : "Apply step"}
                    </button>
                    <button
                      type="button"
                      disabled={isBusy}
                      title={isBusy ? "Working…" : "Discard this pending step without modifying the project"}
                      onClick={() => void onRejectStep(step)}
                    >
                      Reject
                    </button>
                  </>
                )}
                {st.status === "applied" && st.opId && (
                  <button
                    type="button"
                    disabled={isBusy}
                    title="Undo this applied step while it is the latest change"
                    onClick={() => void onRollbackStep(step.id, st.opId!)}
                  >
                    Rollback
                  </button>
                )}
              </div>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function ToolStepRow({
  name,
  status,
  inputPreview,
  summary,
}: {
  name: string;
  status: "running" | "done" | "error";
  inputPreview?: string;
  summary?: string;
}) {
  const glyph = status === "running" ? "●" : status === "done" ? "✓" : "✗";
  const statusLabel = status === "running" ? "running…" : status === "done" ? "done" : "failed";
  const hasDetail = Boolean((inputPreview && inputPreview.trim()) || (summary && summary.trim()));
  if (!hasDetail) {
    return (
      <div className={`ag-step-row ag-step-${status}`}>
        <div className="ag-step-summary">
          <span className="ag-step-glyph" aria-hidden="true">
            {glyph}
          </span>
          <code className="ag-step-name">{name}</code>
          <span className="ag-step-status muted">{statusLabel}</span>
        </div>
      </div>
    );
  }
  return (
    <details className={`ag-step-row ag-step-${status}`}>
      <summary className="ag-step-summary">
        <span className="ag-step-glyph" aria-hidden="true">
          {glyph}
        </span>
        <code className="ag-step-name">{name}</code>
        {inputPreview && <span className="ag-step-preview muted">{inputPreview}</span>}
        <span className="ag-step-status muted">{statusLabel}</span>
      </summary>
      <div className="ag-step-detail">
        {inputPreview && (
          <div className="ag-step-detail-block">
            <span className="muted">Input</span>
            <pre className="ag-step-io">{inputPreview}</pre>
          </div>
        )}
        {summary && (
          <div className="ag-step-detail-block">
            <span className="muted">Result</span>
            <pre className="ag-step-io">{summary}</pre>
          </div>
        )}
      </div>
    </details>
  );
}

export interface StreamingState {
  active: boolean;
  text: string;
  thinking: string;
  activeTools: { id: string; name: string; status: "running" | "done" | "error" }[];
  timeline: TimelineEntry[];
  tasks: OrchestratedTask[];
  domain: string | null;
}

interface ConversationPanelProps {
  conversation: Conversation | null;
  projectId: string | null;
  projectName: string | null;
  projectRevision: number | null;
  providers: ProviderView[];
  selectedProviderId: string;
  selectedModel: string;
  selectedLeadAgent: string;
  selectedMode: AgentMode;
  streaming: StreamingState;
  error: string | null;
  proposalsById: Record<number, AiProposal>;
  stepStates: Record<number, { status: "pending" | "applied" | "rejected" | "error"; opId?: string; message?: string }>;
  busyStepId: number | null;
  onSelectProvider: (providerId: string) => void;
  onSelectModel: (model: string) => void;
  onSelectLeadAgent: (role: string) => void;
  onSelectMode: (mode: AgentMode) => void;
  onOpenModelSettings?: () => void;
  onAttachFiles?: (files: FileList | File[]) => Promise<ChatAttachment[]>;
  onSend: (prompt: string, attachments?: ChatAttachment[]) => Promise<void>;
  onStop: () => Promise<void>;
  onRetry: () => Promise<void>;
  onAcceptStep: (step: AiStep) => Promise<void>;
  onRejectStep: (step: AiStep) => Promise<void>;
  onRollbackStep: (stepId: number, opId: string) => Promise<void>;
  onNewConversation: () => Promise<void>;
}

export function ConversationPanel({
  conversation,
  projectId,
  projectName,
  projectRevision,
  providers,
  selectedProviderId,
  selectedModel,
  selectedLeadAgent,
  selectedMode,
  streaming,
  error,
  proposalsById,
  stepStates,
  busyStepId,
  onSelectProvider,
  onSelectModel,
  onSelectLeadAgent,
  onSelectMode,
  onOpenModelSettings,
  onAttachFiles,
  onSend,
  onStop,
  onRetry,
  onAcceptStep,
  onRejectStep,
  onRollbackStep,
  onNewConversation,
}: ConversationPanelProps) {
  const [draft, setDraft] = useState("");
  const [attachments, setAttachments] = useState<ChatAttachment[]>([]);
  const [attaching, setAttaching] = useState(false);
  const endRef = useRef<HTMLDivElement>(null);
  const attachFileRef = useRef<HTMLInputElement>(null);
  const attachFolderRef = useRef<HTMLInputElement>(null);

  const activeProvider = providers.find((p) => p.id === selectedProviderId) ?? null;
  const activeProvModel = (activeProvider?.model ?? "").trim();
  const providerReady =
    activeProvider !== null &&
    (activeProvider.has_key || !activeProvider.needs_key) &&
    (selectedModel.trim().length > 0 || activeProvModel.length > 0);
  const sendBlocker = streaming.active
    ? "Generation is in progress"
    : !activeProvider
      ? "No model provider selected. Open Model settings to connect one."
      : activeProvider.needs_key && !activeProvider.has_key
        ? `${activeProvider.label} requires an API key in Model settings`
        : !selectedModel.trim() && !activeProvModel
          ? `Select or enter a model for ${activeProvider.label}`
          : draft.trim().length === 0 && attachments.length === 0
            ? "Type an engineering instruction or attach a file"
            : null;

  useEffect(() => {
    if (typeof endRef.current?.scrollIntoView === "function") {
      endRef.current.scrollIntoView({ block: "end" });
    }
  }, [conversation?.messages.length, streaming.text, streaming.activeTools.length, streaming.timeline.length]);

  const addFiles = async (files: FileList | File[] | null) => {
    if (!files || (Array.isArray(files) ? files.length === 0 : files.length === 0) || !onAttachFiles) return;
    setAttaching(true);
    try {
      const added = await onAttachFiles(files);
      if (added.length > 0) {
        setAttachments((prev) => [...prev, ...added]);
      }
    } finally {
      setAttaching(false);
    }
  };

  const onPaste = (e: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = e.clipboardData?.files;
    if (files && files.length > 0 && onAttachFiles) {
      e.preventDefault();
      void addFiles(files);
    }
  };

  const onDrop = (e: DragEvent<HTMLElement>) => {
    const files = e.dataTransfer?.files;
    if (files && files.length > 0 && onAttachFiles) {
      e.preventDefault();
      void addFiles(files);
    }
  };

  const submit = async () => {
    if (sendBlocker) return;
    const text = draft.trim() || `Review attached ${attachments.length} file(s).`;
    const attached = attachments;
    setDraft("");
    setAttachments([]);
    await onSend(text, attached);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void submit();
    } else if (e.key === "Escape" && streaming.active) {
      e.preventDefault();
      void onStop();
    }
  };

  const messages: ConversationMessage[] = conversation?.messages ?? [];
  const lastUserMessage = [...messages].reverse().find((m) => m.role === "user");

  return (
    <div className="ag-chat">
      <header className="ag-chat-header">
        <div className="ag-chat-title">
          <h2>{conversation ? conversation.summary.title : "New engineering conversation"}</h2>
          <span className="muted">
            {projectName ? `${projectName} · r${projectRevision ?? 0}` : "No project open (general Q&A)"}
          </span>
        </div>
        <div className="ag-chat-controls">
          <label className="ag-chat-select-label">
            <span>Provider</span>
            <select
              aria-label="Conversation provider"
              value={selectedProviderId}
              onChange={(e) => onSelectProvider(e.target.value)}
              disabled={streaming.active}
            >
              {providers.length === 0 && <option value="">No providers configured</option>}
              {providers.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label} ({p.status.state})
                </option>
              ))}
            </select>
          </label>
          <label className="ag-chat-select-label">
            <span>Model</span>
            {activeProvider?.models && activeProvider.models.length > 0 ? (
              <select
                aria-label="Conversation model"
                value={selectedModel || activeProvModel}
                onChange={(e) => onSelectModel(e.target.value)}
                disabled={streaming.active || !activeProvider}
              >
                {selectedModel && !activeProvider.models.some((m) => m.id === selectedModel) && (
                  <option value={selectedModel}>{selectedModel}</option>
                )}
                {activeProvModel &&
                  activeProvModel !== selectedModel &&
                  !activeProvider.models.some((m) => m.id === activeProvModel) && (
                    <option value={activeProvModel}>{activeProvModel}</option>
                  )}
                {activeProvider.models.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name ? `${m.name} (${m.id})` : m.id}
                  </option>
                ))}
              </select>
            ) : (
              <input
                aria-label="Conversation model"
                type="text"
                value={selectedModel}
                placeholder={activeProvider?.model || "model id"}
                onChange={(e) => onSelectModel(e.target.value)}
                disabled={streaming.active || !activeProvider}
              />
            )}
          </label>
          <label className="ag-chat-select-label">
            <span>Agent</span>
            <select
              aria-label="Lead agent"
              value={selectedLeadAgent}
              onChange={(e) => onSelectLeadAgent(e.target.value)}
              disabled={streaming.active}
            >
              {LEAD_AGENTS.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.label}
                </option>
              ))}
            </select>
          </label>
          <label className="ag-chat-select-label">
            <span>Mode</span>
            <select
              aria-label="Agent mode"
              value={selectedMode}
              onChange={(e) => onSelectMode(e.target.value as AgentMode)}
              disabled={streaming.active}
            >
              {AGENT_MODES.map((m) => (
                <option key={m.id} value={m.id} title={m.detail}>
                  {m.label}
                </option>
              ))}
            </select>
          </label>
          {onOpenModelSettings && (
            <button type="button" onClick={onOpenModelSettings} title="Configure model providers and API keys">
              Providers…
            </button>
          )}
          <button type="button" onClick={() => void onNewConversation()} disabled={streaming.active} title="Start a new conversation">
            New chat
          </button>
        </div>
      </header>

      <div className="ag-chat-messages" role="log" aria-label="Conversation messages">
        {messages.length === 0 && !streaming.active ? (
          <EmptyState
            title={providerReady ? "Ready for engineering instructions" : "Connect a model provider to start"}
            action={
              !providerReady && onOpenModelSettings ? (
                <button type="button" className="primary" onClick={onOpenModelSettings}>
                  Open Model settings
                </button>
              ) : undefined
            }
          >
            {providerReady
              ? "Ask about the schematic, inspect nets, run ERC/DRC checks, compare components, or request a PCB placement/routing proposal."
              : "Configure a native model provider (NVIDIA NIM, Anthropic, OpenAI, Gemini, Ollama, etc.) in Model settings."}
          </EmptyState>
        ) : (
          messages.map((m) => (
            <article
              key={m.id}
              className={`ag-chat-msg ag-chat-msg-${m.role}`}
              data-role={m.role}
            >
              <header className="ag-msg-head">
                <strong>{m.role === "user" ? "Engineer" : `EAK (${m.agent_role || "lead"})`}</strong>
                {m.model && <span className="muted">{m.model}</span>}
                {m.revision_before != null && m.revision_after != null && (
                  <span className="muted">
                    r{m.revision_before}
                    {m.revision_after !== m.revision_before ? ` → r${m.revision_after}` : ""}
                  </span>
                )}
                {m.outcome && (
                  <Pill tone={m.outcome === "completed" ? "ok" : m.outcome === "cancelled" ? "warn" : "bad"}>
                    {m.outcome}
                  </Pill>
                )}
              </header>
              <div className="ag-msg-body">{renderFormattedText(m.text)}</div>
              {m.tool_calls.length > 0 && (
                <details
                  className="ag-steps-group"
                  open={m.tool_calls.length <= 4}
                  aria-label="Tool calls"
                >
                  <summary className="muted">
                    Execution steps ({m.tool_calls.length})
                  </summary>
                  <div className="ag-timeline">
                    {m.tool_calls.map((tc) => (
                      <ToolStepRow
                        key={tc.id}
                        name={tc.name}
                        status={tc.is_error ? "error" : "done"}
                        inputPreview={tc.input_preview}
                        summary={tc.summary}
                      />
                    ))}
                  </div>
                </details>
              )}
              {m.proposal_ids.map((pid) => {
                const prop = proposalsById[pid];
                if (!prop) return null;
                return (
                  <ProposalCard
                    key={pid}
                    proposal={prop}
                    projectRevision={projectRevision}
                    stepStates={stepStates}
                    onAcceptStep={onAcceptStep}
                    onRejectStep={onRejectStep}
                    onRollbackStep={onRollbackStep}
                    busyStepId={busyStepId}
                  />
                );
              })}
              {m.error && <p className="ag-notice bad">{m.error}</p>}
            </article>
          ))
        )}

        {streaming.active && (
          <article className="ag-chat-msg ag-chat-msg-assistant ag-chat-streaming" aria-live="polite">
            <header className="ag-msg-head">
              <strong>EAK ({selectedLeadAgent})</strong>
              <Pill tone="info">Streaming</Pill>
              {streaming.domain && <span className="muted">{streaming.domain}</span>}
            </header>
            {streaming.thinking && (
              <details className="ag-chat-thinking">
                <summary className="muted">Reasoning…</summary>
                <pre>{streaming.thinking}</pre>
              </details>
            )}
            {streaming.tasks.length > 0 && (
              <div className="ag-plan-steps" aria-label="Execution plan">
                {streaming.tasks.map((t) => (
                  <div key={t.id} className={`ag-plan-step ag-plan-step-${t.status}`}>
                    <span className="ag-step-glyph" aria-hidden="true">
                      {t.status === "completed"
                        ? "✓"
                        : t.status === "running"
                          ? "●"
                          : t.status === "failed"
                            ? "✗"
                            : "○"}
                    </span>
                    <span className="ag-plan-step-title">{t.title}</span>
                  </div>
                ))}
              </div>
            )}
            <div className="ag-msg-body ag-timeline">
              {streaming.timeline.length > 0 ? (
                streaming.timeline.map((entry, idx) =>
                  entry.kind === "text" ? (
                    <div key={`txt-${idx}`}>{renderFormattedText(entry.text)}</div>
                  ) : (
                    <ToolStepRow
                      key={entry.id}
                      name={entry.name}
                      status={entry.status}
                      inputPreview={entry.inputPreview}
                      summary={entry.summary}
                    />
                  ),
                )
              ) : streaming.activeTools.length > 0 ? (
                streaming.activeTools.map((t) => (
                  <ToolStepRow key={t.id} name={t.name} status={t.status} />
                ))
              ) : streaming.text ? (
                renderFormattedText(streaming.text)
              ) : (
                <p className="muted">Thinking…</p>
              )}
            </div>
          </article>
        )}

        {error && (
          <div className="ag-chat-error" role="alert">
            <span>{error}</span>
            {lastUserMessage && !streaming.active && (
              <button type="button" onClick={() => void onRetry()}>
                Retry
              </button>
            )}
          </div>
        )}
        <div ref={endRef} />
      </div>

      <footer
        className="ag-chat-composer"
        onDragOver={(e) => e.preventDefault()}
        onDrop={onDrop}
      >
        {attachments.length > 0 && (
          <div className="ag-attach-list" aria-label="Attached files">
            {attachments.map((att, idx) => (
              <span key={`${att.name}-${idx}`} className="ag-attach-chip">
                <span>{att.relPath || att.name}</span>
                <button
                  type="button"
                  className="ag-icon-btn"
                  aria-label={`Remove ${att.name}`}
                  onClick={() => setAttachments((prev) => prev.filter((_, i) => i !== idx))}
                >
                  ×
                </button>
              </span>
            ))}
          </div>
        )}
        <textarea
          aria-label="Engineering instruction"
          rows={3}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          placeholder={
            projectName
              ? `Ask about ${projectName}, attach PDFs/screenshots/files, or propose a schematic/PCB change… (Enter to send)`
              : "Ask an electronics engineering question or open a project to edit… (Enter to send)"
          }
          disabled={streaming.active}
        />
        <div className="ag-chat-composer-bar">
          <span className="muted">
            {activeProvider ? `${activeProvider.label} · ${selectedModel || activeProvider.model || "no model"}` : "No provider selected"}
            {" · "}
            {selectedMode === "manual" ? "Propose mode (safe)" : selectedMode}
          </span>
          <div className="ag-actions">
            {onAttachFiles && (
              <>
                <button
                  type="button"
                  disabled={streaming.active || attaching || !projectId}
                  title={projectId ? "Attach PDFs, screenshots, datasheets, or code files" : "Open a project to attach files"}
                  onClick={() => attachFileRef.current?.click()}
                >
                  {attaching ? "Attaching…" : "+ Attach"}
                </button>
                <button
                  type="button"
                  disabled={streaming.active || attaching || !projectId}
                  title={projectId ? "Attach a folder into the project" : "Open a project to attach folders"}
                  onClick={() => attachFolderRef.current?.click()}
                >
                  + Folder
                </button>
                <input
                  ref={attachFileRef}
                  type="file"
                  multiple
                  hidden
                  aria-hidden="true"
                  onChange={(e) => {
                    void addFiles(e.target.files);
                    e.target.value = "";
                  }}
                />
                <input
                  ref={attachFolderRef}
                  type="file"
                  multiple
                  hidden
                  aria-hidden="true"
                  {...({ webkitdirectory: "" } as Record<string, string>)}
                  onChange={(e) => {
                    void addFiles(e.target.files);
                    e.target.value = "";
                  }}
                />
              </>
            )}
            {streaming.active ? (
              <button type="button" className="danger" onClick={() => void onStop()}>
                Stop generation
              </button>
            ) : (
              <button
                type="button"
                className="primary"
                disabled={Boolean(sendBlocker)}
                title={sendBlocker ?? "Send instruction to EAK"}
                onClick={() => void submit()}
              >
                Send
              </button>
            )}
          </div>
        </div>
      </footer>
    </div>
  );
}
