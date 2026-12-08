import { Form, router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { MarkdownMessage } from '@/components/MarkdownMessage';
import { formatUsdMicros, type Approval, type Bot, type Message, type Thread } from '@/types/pulse';

interface ChatPanelProps {
    bot: Bot | null;
    thread: Thread | null;
    messages: Message[];
    pendingApprovals: Approval[];
    streamingText: string;
    isStreaming: boolean;
}

interface ParsedToolCall {
    id: string;
    name: string;
    arguments: unknown;
}

export function ChatPanel({ bot, thread, messages, pendingApprovals, streamingText, isStreaming }: ChatPanelProps) {
    const [draft, setDraft] = useState('');
    const [showModelConfig, setShowModelConfig] = useState(false);
    const [sending, setSending] = useState(false);
    const [compacting, setCompacting] = useState(false);
    const bottomRef = useRef<HTMLDivElement | null>(null);

    useEffect(() => {
        bottomRef.current?.scrollIntoView({ behavior: 'smooth' });
    }, [messages.length, streamingText, pendingApprovals.length]);

    if (!bot) {
        return (
            <div className="flex flex-1 items-center justify-center rounded-2xl border border-dashed border-zinc-800 p-10 text-sm text-zinc-500">
                Create or select a specialist bot to start chatting.
            </div>
        );
    }

    if (!thread) {
        return (
            <div className="flex flex-1 flex-col items-center justify-center gap-4 rounded-2xl border border-dashed border-zinc-800 bg-zinc-900/30 p-10 text-center">
                <div className="text-3xl">{bot.avatar_emoji}</div>
                <div>
                    <h2 className="text-base font-semibold text-white">{bot.name}</h2>
                    <p className="mt-1 max-w-md text-sm text-zinc-400">
                        {bot.description ?? 'Start a thread to message this specialist bot.'}
                    </p>
                </div>
                <Form action={`/bots/${bot.id}/threads`} method="post">
                    {({ processing }) => (
                        <button
                            type="submit"
                            disabled={processing}
                            className="rounded-xl bg-white px-4 py-2 text-sm font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                        >
                            {processing ? 'Starting...' : `Start Thread with ${bot.name}`}
                        </button>
                    )}
                </Form>
            </div>
        );
    }

    const effectiveProvider = thread.provider_override ?? bot.default_provider;
    const effectiveModel = thread.model_override ?? bot.default_model;
    const activeRunning = isStreaming || thread.status === 'running';
    const awaitingApproval = thread.status === 'awaiting_approval' || pendingApprovals.length > 0;

    const submitMessage = () => {
        const trimmed = draft.trim();
        if (!trimmed || sending) return;

        setSending(true);
        router.post(
            `/threads/${thread.id}/messages`,
            { content_md: trimmed },
            {
                preserveScroll: true,
                onSuccess: () => setDraft(''),
                onFinish: () => setSending(false),
            },
        );
    };

    return (
        <div className="flex min-h-[70vh] flex-1 flex-col overflow-hidden rounded-2xl border border-zinc-800 bg-zinc-900/50">
            <header className="flex flex-wrap items-center justify-between gap-3 border-b border-zinc-800 px-4 py-3">
                <div className="min-w-0">
                    <div className="flex items-center gap-2">
                        <span className="text-lg">{bot.avatar_emoji}</span>
                        <h2 className="truncate text-sm font-semibold text-white">{thread.title}</h2>
                        {thread.compacted_through_message_id !== null && (
                            <span className="rounded-full bg-zinc-800 px-2 py-0.5 text-[10px] font-medium text-zinc-300">
                                compacted
                            </span>
                        )}
                        {awaitingApproval ? (
                            <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2 py-0.5 text-xs text-amber-300">
                                awaiting approval
                            </span>
                        ) : activeRunning ? (
                            <span className="inline-flex items-center gap-1 rounded-full bg-sky-500/15 px-2 py-0.5 text-xs text-sky-300">
                                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-sky-400" />
                                thinking
                            </span>
                        ) : null}
                    </div>
                    <p className="mt-0.5 text-xs text-zinc-400">
                        {effectiveProvider} · {effectiveModel}
                    </p>
                </div>

                <div className="flex items-center gap-2">
                    {messages.length > 6 && (
                        <button
                            type="button"
                            disabled={compacting || activeRunning}
                            onClick={() => {
                                setCompacting(true);
                                router.post(
                                    `/threads/${thread.id}/compact`,
                                    {},
                                    {
                                        preserveScroll: true,
                                        onFinish: () => setCompacting(false),
                                    },
                                );
                            }}
                            className="rounded-lg bg-zinc-800 px-2.5 py-1.5 text-xs font-medium text-zinc-200 transition hover:bg-zinc-700 disabled:opacity-50"
                        >
                            {compacting ? 'Compacting...' : 'Compact'}
                        </button>
                    )}
                    <button
                        type="button"
                        onClick={() => setShowModelConfig((open) => !open)}
                        className="rounded-lg bg-zinc-800 px-2.5 py-1.5 text-xs font-medium text-zinc-200 transition hover:bg-zinc-700"
                    >
                        {showModelConfig ? 'Hide Model' : 'Model'}
                    </button>
                    <button
                        type="button"
                        onClick={() => router.delete(`/threads/${thread.id}`)}
                        className="rounded-lg bg-zinc-800/80 px-2.5 py-1.5 text-xs font-medium text-rose-300 transition hover:bg-zinc-700"
                    >
                        Delete
                    </button>
                </div>
            </header>

            {showModelConfig && (
                <div className="flex flex-col gap-2.5 border-b border-zinc-800 bg-zinc-950/80 p-3">
                    <datalist id="pulse-model-suggestions">
                        <option value="anthropic/claude-sonnet-5.5" />
                        <option value="anthropic/claude-opus-5.5" />
                        <option value="anthropic/claude-haiku-5.5" />
                        <option value="google/gemini-3.8-flash" />
                        <option value="google/gemini-3.5-flash-lite" />
                        <option value="openai/gpt-5.6-luna-pro" />
                        <option value="openai/gpt-5.5-pro" />
                    </datalist>

                    <Form
                        action={`/threads/${thread.id}`}
                        method="patch"
                        onSuccess={() => setShowModelConfig(false)}
                        className="grid gap-2 sm:grid-cols-4"
                    >
                        {({ processing }) => (
                            <>
                                <input
                                    name="title"
                                    defaultValue={thread.title}
                                    placeholder="Thread title"
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                />
                                <select
                                    name="provider_override"
                                    defaultValue={thread.provider_override ?? ''}
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                >
                                    <option value="">Default ({bot.default_provider})</option>
                                    <option value="openrouter">OpenRouter</option>
                                    <option value="anthropic">Anthropic</option>
                                    <option value="openai">OpenAI</option>
                                    <option value="google">Google Gemini</option>
                                    <option value="custom">Custom OpenAI-compatible</option>
                                </select>
                                <input
                                    name="model_override"
                                    list="pulse-model-suggestions"
                                    defaultValue={thread.model_override ?? ''}
                                    placeholder={`Override (${bot.default_model})`}
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                />
                                <button
                                    type="submit"
                                    disabled={processing}
                                    className="rounded-lg bg-white px-3 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                                >
                                    {processing ? 'Saving...' : 'Save Thread'}
                                </button>
                            </>
                        )}
                    </Form>

                    <Form
                        action={`/bots/${bot.id}`}
                        method="patch"
                        onSuccess={() => setShowModelConfig(false)}
                        className="grid gap-2 border-t border-zinc-800/80 pt-2.5 sm:grid-cols-4"
                    >
                        {({ processing }) => (
                            <>
                                <div className="flex items-center text-[11px] font-medium text-zinc-400">
                                    Bot default ({bot.name})
                                </div>
                                <select
                                    name="default_provider"
                                    defaultValue={bot.default_provider}
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                >
                                    <option value="openrouter">OpenRouter</option>
                                    <option value="anthropic">Anthropic</option>
                                    <option value="openai">OpenAI</option>
                                    <option value="google">Google Gemini</option>
                                    <option value="custom">Custom OpenAI-compatible</option>
                                </select>
                                <input
                                    name="default_model"
                                    list="pulse-model-suggestions"
                                    defaultValue={bot.default_model}
                                    required
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                />
                                <button
                                    type="submit"
                                    disabled={processing}
                                    className="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-1.5 text-xs font-medium text-zinc-200 transition hover:bg-zinc-800 disabled:opacity-50"
                                >
                                    {processing ? 'Saving...' : 'Save Bot Default'}
                                </button>
                            </>
                        )}
                    </Form>
                </div>
            )}

            <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-4">
                {messages.length === 0 && !streamingText && (
                    <div className="my-auto text-center text-sm text-zinc-500">
                        Send a message to {bot.name}. Memory from <code className="text-zinc-300">SOUL.md</code>,{' '}
                        <code className="text-zinc-300">USER.md</code>, and{' '}
                        <code className="text-zinc-300">MEMORY.md</code> plus granted tools load automatically.
                    </div>
                )}

                {messages.map((message) => {
                    if (message.role === 'tool') {
                        return (
                            <details
                                key={message.id}
                                className="max-w-3xl rounded-xl border border-zinc-800 bg-zinc-950/70 px-3.5 py-2 text-xs text-zinc-300"
                            >
                                <summary className="cursor-pointer font-mono text-sky-300">
                                    tool result: {message.model ?? message.tool_call_id ?? 'tool'}
                                </summary>
                                <pre className="mt-2 overflow-x-auto whitespace-pre-wrap text-[11px] text-zinc-400">
                                    {message.content_md}
                                </pre>
                            </details>
                        );
                    }

                    const isUser = message.role === 'user';
                    const parsedCalls: ParsedToolCall[] = (() => {
                        if (!message.tool_calls_json) return [];
                        try {
                            const parsed: unknown = JSON.parse(message.tool_calls_json);
                            return Array.isArray(parsed) ? (parsed as ParsedToolCall[]) : [];
                        } catch {
                            return [];
                        }
                    })();

                    return (
                        <div key={message.id} className={`flex flex-col ${isUser ? 'items-end' : 'items-start'}`}>
                            <div
                                className={`max-w-3xl rounded-2xl px-4 py-3 text-sm leading-relaxed ${
                                    isUser
                                        ? 'whitespace-pre-wrap bg-white text-zinc-950'
                                        : message.error_text
                                          ? 'whitespace-pre-wrap border border-rose-500/40 bg-rose-500/10 text-rose-200'
                                          : 'border border-zinc-800 bg-zinc-950 text-zinc-100'
                                }`}
                            >
                                {message.error_text ? (
                                    message.error_text
                                ) : isUser ? (
                                    message.content_md
                                ) : message.content_md ? (
                                    <MarkdownMessage content={message.content_md} />
                                ) : null}
                                {parsedCalls.length > 0 && (
                                    <div
                                        className={
                                            message.content_md
                                                ? 'mt-2 flex flex-wrap gap-1.5'
                                                : 'flex flex-wrap gap-1.5'
                                        }
                                    >
                                        {parsedCalls.map((call) => (
                                            <code
                                                key={call.id}
                                                className="rounded bg-zinc-800 px-2 py-0.5 text-xs text-sky-300"
                                            >
                                                call: {call.name}
                                            </code>
                                        ))}
                                    </div>
                                )}
                            </div>

                            {!isUser && !message.error_text && (
                                <div className="mt-1 flex flex-wrap items-center gap-2 px-1 text-[11px] text-zinc-500">
                                    <span>{message.model ?? effectiveModel}</span>
                                    <span>·</span>
                                    <span>
                                        {message.input_tokens.toLocaleString()} in /{' '}
                                        {message.output_tokens.toLocaleString()} out
                                    </span>
                                    {message.cached_tokens > 0 && (
                                        <>
                                            <span>·</span>
                                            <span className="text-emerald-400">
                                                {message.cached_tokens.toLocaleString()} cached
                                            </span>
                                        </>
                                    )}
                                    <span>·</span>
                                    <span className="text-zinc-300">{formatUsdMicros(message.cost_usd_micros)}</span>
                                </div>
                            )}
                        </div>
                    );
                })}

                {pendingApprovals.map((approval) => (
                    <div
                        key={approval.id}
                        className="max-w-2xl rounded-2xl border border-amber-500/40 bg-amber-500/10 p-4"
                    >
                        <div className="flex items-center justify-between gap-2">
                            <span className="text-xs font-semibold text-amber-200">Approval Required</span>
                            <code className="rounded bg-zinc-950 px-2 py-0.5 text-xs text-sky-300">
                                {approval.tool_name}
                            </code>
                        </div>
                        <pre className="mt-2 overflow-x-auto rounded-xl bg-zinc-950 p-2.5 text-xs text-zinc-300">
                            {approval.tool_args_json}
                        </pre>
                        <div className="mt-3 flex flex-wrap items-center gap-2">
                            <Form action={`/approvals/${approval.id}/decision`} method="post">
                                {({ processing }) => (
                                    <>
                                        <input type="hidden" name="decision" value="approved" />
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-emerald-400 disabled:opacity-50"
                                        >
                                            Approve Once
                                        </button>
                                    </>
                                )}
                            </Form>
                            <Form action={`/approvals/${approval.id}/decision`} method="post">
                                {({ processing }) => (
                                    <>
                                        <input type="hidden" name="decision" value="always_allow" />
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-sky-400 disabled:opacity-50"
                                        >
                                            Always Allow
                                        </button>
                                    </>
                                )}
                            </Form>
                            <Form action={`/approvals/${approval.id}/decision`} method="post">
                                {({ processing }) => (
                                    <>
                                        <input type="hidden" name="decision" value="denied" />
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded-lg bg-zinc-800 px-3 py-1.5 text-xs font-semibold text-rose-300 hover:bg-zinc-700 disabled:opacity-50"
                                        >
                                            Deny
                                        </button>
                                    </>
                                )}
                            </Form>
                        </div>
                    </div>
                ))}

                {streamingText && (
                    <div className="flex flex-col items-start">
                        <div className="max-w-3xl rounded-2xl border border-sky-500/30 bg-zinc-950 px-4 py-3 text-sm leading-relaxed text-zinc-100">
                            <MarkdownMessage content={streamingText} />
                            <span className="mt-1 inline-block h-3.5 w-1.5 animate-pulse bg-sky-400 align-middle" />
                        </div>
                    </div>
                )}

                <div ref={bottomRef} />
            </div>

            <div className="border-t border-zinc-800 bg-zinc-950/70 p-3">
                <div className="flex items-end gap-2">
                    <textarea
                        value={draft}
                        onChange={(event) => setDraft(event.target.value)}
                        onKeyDown={(event) => {
                            if (event.key === 'Enter' && !event.shiftKey) {
                                event.preventDefault();
                                submitMessage();
                            }
                        }}
                        rows={2}
                        placeholder={
                            activeRunning
                                ? `Send a follow-up to steer ${bot.name} on its next step...`
                                : `Message ${bot.name}... (Enter to send, Shift+Enter for newline)`
                        }
                        className="min-h-[44px] flex-1 resize-none rounded-xl border border-zinc-800 bg-zinc-900 px-3 py-2 text-sm text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                    />
                    <button
                        type="button"
                        onClick={submitMessage}
                        disabled={sending || !draft.trim()}
                        className="rounded-xl bg-white px-4 py-2.5 text-sm font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-40"
                    >
                        {sending ? 'Sending...' : 'Send'}
                    </button>
                </div>
            </div>
        </div>
    );
}
