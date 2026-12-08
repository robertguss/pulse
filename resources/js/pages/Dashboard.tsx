import { Form, Head, Link, router, usePage } from '@inertiajs/react';
import { useConnectionStatus, useEcho } from '@laravel/echo-react';
import { useEffect, useRef, useState } from 'react';
import { ApprovalsPanel } from '@/components/ApprovalsPanel';
import { ChatPanel } from '@/components/ChatPanel';
import { IntegrationsPanel } from '@/components/IntegrationsPanel';
import { MemoryPanel } from '@/components/MemoryPanel';
import { RoutinesPanel } from '@/components/RoutinesPanel';
import { SettingsPanel } from '@/components/SettingsPanel';
import {
    formatUsdMicros,
    type Approval,
    type Bot,
    type BotMcpGrant,
    type BotMemory,
    type GuardrailStatus,
    type McpInstanceSummary,
    type McpOAuthStatus,
    type Message,
    type ProviderKeySummary,
    type PushSubscriptionSummary,
    type Routine,
    type SearchHit,
    type SpendSummary,
    type Thread,
    type ToolPolicy,
    type WorkspaceTab,
} from '@/types/pulse';

interface Props {
    bots: Bot[];
    activeBot: Bot | null;
    threads: Thread[];
    routines: Routine[];
    activeThread: Thread | null;
    messages: Message[];
    userMd: string;
    botMemory: BotMemory | null;
    approvals: Approval[];
    providerKeys: ProviderKeySummary[];
    mcpInstances: McpInstanceSummary[];
    mcpSecretKeys: Record<number, string[]>;
    mcpOAuthStatus: Record<number, McpOAuthStatus>;
    pushSubscriptions: PushSubscriptionSummary[];
    botGrants: BotMcpGrant[];
    toolPolicies: ToolPolicy[];
    allBuiltins: string[];
    spend: SpendSummary;
    guardrails: GuardrailStatus;
    activeTab: WorkspaceTab;
}

interface ThreadDeltaEvent {
    thread_id: number;
    bot_id: number;
    delta: string;
}

interface ThreadDoneEvent {
    thread_id: number;
    bot_id: number;
}

export default function Dashboard({
    bots,
    activeBot,
    threads,
    routines,
    activeThread,
    messages,
    userMd,
    botMemory,
    approvals,
    providerKeys,
    mcpInstances,
    mcpSecretKeys,
    mcpOAuthStatus,
    pushSubscriptions,
    botGrants,
    toolPolicies,
    allBuiltins,
    spend,
    guardrails,
    activeTab,
}: Props) {
    const page = usePage<{
        status?: string | null;
        ownerEmail?: string | null;
        vapidPublicKey?: string | null;
    }>();
    const connectionStatus = useConnectionStatus();
    const [tab, setTab] = useState<WorkspaceTab>(activeTab);
    const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
    const [showNewBotForm, setShowNewBotForm] = useState(false);
    const [streamingText, setStreamingText] = useState('');
    const [isStreaming, setIsStreaming] = useState(false);
    const [searchText, setSearchText] = useState('');
    const [searchHits, setSearchHits] = useState<SearchHit[]>([]);
    const activeThreadIdRef = useRef<number | null>(activeThread?.id ?? null);
    activeThreadIdRef.current = activeThread?.id ?? null;

    useEffect(() => {
        setTab(activeTab);
    }, [activeTab]);

    useEffect(() => {
        setStreamingText('');
        setIsStreaming(activeThread?.status === 'running');
    }, [activeThread?.id, activeThread?.status, messages.length]);

    useEffect(() => {
        if (activeThread?.status !== 'running') {
            return;
        }

        const interval = setInterval(() => {
            router.reload({ only: ['messages', 'threads', 'activeThread', 'spend', 'guardrails', 'approvals'] });
        }, 2500);

        return () => clearInterval(interval);
    }, [activeThread?.id, activeThread?.status]);

    useEffect(() => {
        const trimmed = searchText.trim();
        if (trimmed.length < 2) {
            setSearchHits([]);
            return;
        }

        const controller = new AbortController();
        const timer = setTimeout(() => {
            void fetch(`/api/v1/search?q=${encodeURIComponent(trimmed)}`, {
                signal: controller.signal,
            })
                .then((res) => res.json())
                .then((data: { hits?: SearchHit[] }) => setSearchHits(data.hits ?? []))
                .catch(() => {});
        }, 200);

        return () => {
            clearTimeout(timer);
            controller.abort();
        };
    }, [searchText]);

    useEcho('pulse.workspace', ['ApprovalRequested', 'ApprovalResolved'], () => {
        router.reload({ only: ['approvals', 'threads', 'activeThread', 'toolPolicies'] });
    });

    useEcho('pulse.workspace', 'RoutineTriggered', () => {
        router.reload({ only: ['threads', 'routines'] });
    });

    useEcho<ThreadDeltaEvent>(
        'pulse.workspace',
        'ThreadDelta',
        (event) => {
            if (activeThreadIdRef.current !== null && event.thread_id === activeThreadIdRef.current) {
                setIsStreaming(true);
                setStreamingText((prev) => prev + event.delta);
            }
        },
        [activeThread?.id],
    );

    useEcho<ThreadDoneEvent>(
        'pulse.workspace',
        ['ThreadToolCompleted', 'ThreadCompleted', 'ThreadFailed'],
        (event) => {
            if (activeThreadIdRef.current === null || event.thread_id === activeThreadIdRef.current) {
                setIsStreaming(false);
                setStreamingText('');
                router.reload({ only: ['messages', 'threads', 'activeThread', 'spend', 'guardrails', 'approvals'] });
            } else {
                router.reload({ only: ['threads', 'spend', 'guardrails'] });
            }
        },
        [activeThread?.id],
    );

    const pendingApprovals = approvals.filter((item) => item.status === 'pending').length;
    const threadPendingApprovals = activeThread
        ? approvals.filter((item) => item.status === 'pending' && item.thread_id === activeThread.id)
        : [];
    const statusBadgeClass =
        connectionStatus === 'connected'
            ? 'bg-emerald-500/15 text-emerald-300 ring-emerald-500/30'
            : 'bg-amber-500/15 text-amber-300 ring-amber-500/30';

    return (
        <>
            <Head title={activeBot ? `${activeBot.name} · Pulse` : 'Pulse'} />
            <div className="flex min-h-screen flex-col bg-zinc-950 text-zinc-100 md:flex-row">
                <header className="flex items-center justify-between border-b border-zinc-800 bg-zinc-900/90 px-4 py-3 md:hidden">
                    <button
                        type="button"
                        onClick={() => setMobileMenuOpen((open) => !open)}
                        className="rounded-lg border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs font-medium text-zinc-200"
                    >
                        {mobileMenuOpen ? 'Close' : 'Bots & Threads'}
                    </button>
                    <div className="flex items-center gap-1.5 text-sm font-semibold text-white">
                        <span>{activeBot?.avatar_emoji ?? '🤖'}</span>
                        <span>{activeBot?.name ?? 'Pulse'}</span>
                    </div>
                    <span
                        className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ring-1 ${statusBadgeClass}`}
                    >
                        <span className="h-1.5 w-1.5 rounded-full bg-current" />
                        {connectionStatus}
                    </span>
                </header>

                <aside
                    className={`${
                        mobileMenuOpen ? 'flex' : 'hidden'
                    } w-full shrink-0 flex-col gap-4 border-b border-zinc-800 bg-zinc-900/70 p-4 md:flex md:w-76 md:border-r md:border-b-0`}
                >
                    <div className="flex items-center justify-between gap-2">
                        <div className="min-w-0">
                            <h1 className="text-lg font-semibold tracking-tight text-white">Pulse</h1>
                            <p className="truncate text-xs text-zinc-400">
                                Spend: {formatUsdMicros(spend.total_cost_usd_micros)}
                                {page.props.ownerEmail ? ` · ${page.props.ownerEmail}` : ''}
                            </p>
                        </div>
                        <span
                            className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium ring-1 ${statusBadgeClass}`}
                        >
                            <span className="h-1.5 w-1.5 rounded-full bg-current" />
                            {connectionStatus}
                        </span>
                    </div>

                    <div className="relative">
                        <input
                            value={searchText}
                            onChange={(event) => setSearchText(event.target.value)}
                            placeholder="Search all transcripts..."
                            className="w-full rounded-xl border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                        />
                        {searchHits.length > 0 && (
                            <div className="absolute right-0 left-0 z-20 mt-1 max-h-64 overflow-y-auto rounded-xl border border-zinc-700 bg-zinc-950 p-1.5 shadow-xl">
                                {searchHits.map((hit) => (
                                    <Link
                                        key={hit.message_id}
                                        href={`/?bot=${hit.bot_slug}&thread=${hit.thread_id}`}
                                        onClick={() => {
                                            setSearchText('');
                                            setSearchHits([]);
                                        }}
                                        className="block rounded-lg px-2.5 py-2 text-left transition hover:bg-zinc-800"
                                    >
                                        <div className="flex items-center justify-between text-xs font-medium text-white">
                                            <span className="truncate">{hit.thread_title}</span>
                                            <span className="ml-2 text-[10px] text-zinc-400">{hit.bot_name}</span>
                                        </div>
                                        <p className="mt-0.5 line-clamp-2 text-[11px] text-zinc-400">{hit.snippet}</p>
                                    </Link>
                                ))}
                            </div>
                        )}
                    </div>

                    <div>
                        <div className="mb-2 flex items-center justify-between">
                            <span className="text-xs font-medium tracking-wider text-zinc-400 uppercase">Bots</span>
                            <button
                                type="button"
                                onClick={() => setShowNewBotForm((open) => !open)}
                                className="rounded-md bg-zinc-800 px-2 py-1 text-xs font-medium text-zinc-200 transition hover:bg-zinc-700"
                            >
                                {showNewBotForm ? 'Close' : '+ New Bot'}
                            </button>
                        </div>

                        {showNewBotForm && (
                            <Form
                                action="/bots"
                                method="post"
                                resetOnSuccess
                                onSuccess={() => setShowNewBotForm(false)}
                                className="mb-3 flex flex-col gap-2 rounded-xl border border-zinc-800 bg-zinc-950 p-3"
                            >
                                {({ errors, processing }) => (
                                    <>
                                        <input
                                            name="name"
                                            placeholder="Bot name"
                                            required
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                        />
                                        {errors.name && <p className="text-xs text-rose-400">{errors.name}</p>}
                                        <input
                                            name="slug"
                                            placeholder="slug (e.g. work)"
                                            required
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                        />
                                        {errors.slug && <p className="text-xs text-rose-400">{errors.slug}</p>}
                                        <input
                                            name="avatar_emoji"
                                            defaultValue="🤖"
                                            required
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                        />
                                        <input
                                            name="description"
                                            placeholder="Short role description"
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                        />
                                        <select
                                            name="default_provider"
                                            defaultValue="openrouter"
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                        >
                                            <option value="openrouter">OpenRouter</option>
                                            <option value="anthropic">Anthropic</option>
                                            <option value="openai">OpenAI</option>
                                            <option value="google">Google Gemini</option>
                                            <option value="custom">Custom</option>
                                        </select>
                                        <input
                                            name="default_model"
                                            defaultValue="anthropic/claude-sonnet-5.5"
                                            required
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-200 focus:border-zinc-600 focus:outline-none"
                                        />
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded-lg bg-white px-3 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                                        >
                                            {processing ? 'Creating...' : 'Create Bot'}
                                        </button>
                                    </>
                                )}
                            </Form>
                        )}

                        <nav className="flex flex-col gap-1">
                            {bots.map((bot) => {
                                const active = activeBot?.id === bot.id;

                                return (
                                    <Link
                                        key={bot.id}
                                        href={`/?bot=${bot.slug}&tab=${tab}`}
                                        onClick={() => setMobileMenuOpen(false)}
                                        className={`flex items-start gap-2.5 rounded-xl px-3 py-2 text-left transition ${
                                            active
                                                ? 'bg-zinc-800 text-white ring-1 ring-zinc-700'
                                                : 'text-zinc-300 hover:bg-zinc-800/50'
                                        }`}
                                    >
                                        <span className="text-base leading-none">{bot.avatar_emoji}</span>
                                        <div className="min-w-0 flex-1">
                                            <div className="truncate text-sm font-medium">{bot.name}</div>
                                            <div className="truncate text-[11px] text-zinc-400">
                                                {bot.default_model}
                                            </div>
                                        </div>
                                    </Link>
                                );
                            })}
                        </nav>
                    </div>

                    {activeBot && (
                        <div className="flex flex-1 flex-col border-t border-zinc-800 pt-3">
                            <div className="mb-2 flex items-center justify-between">
                                <span className="text-xs font-medium tracking-wider text-zinc-400 uppercase">
                                    Threads
                                </span>
                                <Form action={`/bots/${activeBot.id}/threads`} method="post">
                                    {({ processing }) => (
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded-md bg-zinc-800 px-2 py-1 text-xs font-medium text-zinc-200 transition hover:bg-zinc-700 disabled:opacity-50"
                                        >
                                            + New Chat
                                        </button>
                                    )}
                                </Form>
                            </div>

                            <div className="flex flex-col gap-1 overflow-y-auto">
                                {threads.map((item) => {
                                    const selected = activeThread?.id === item.id;

                                    return (
                                        <Link
                                            key={item.id}
                                            href={`/?bot=${activeBot.slug}&thread=${item.id}&tab=chat`}
                                            onClick={() => setMobileMenuOpen(false)}
                                            className={`flex items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-xs transition ${
                                                selected
                                                    ? 'bg-zinc-800 text-white'
                                                    : 'text-zinc-400 hover:bg-zinc-800/40 hover:text-zinc-200'
                                            }`}
                                        >
                                            <div className="flex min-w-0 items-center gap-1.5">
                                                <span className="truncate">{item.title}</span>
                                                {item.source === 'routine' && (
                                                    <span className="shrink-0 rounded bg-zinc-800 px-1 py-0.5 text-[9px] font-medium text-zinc-400 uppercase">
                                                        routine
                                                    </span>
                                                )}
                                            </div>
                                            {item.status === 'running' && (
                                                <span className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-sky-400" />
                                            )}
                                            {item.status === 'awaiting_approval' && (
                                                <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-amber-400" />
                                            )}
                                        </Link>
                                    );
                                })}
                                {threads.length === 0 && (
                                    <p className="px-2 py-1 text-xs text-zinc-500">No threads yet.</p>
                                )}
                            </div>
                        </div>
                    )}
                </aside>

                <main className="flex flex-1 flex-col gap-4 p-4 md:p-6">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="inline-flex flex-wrap rounded-xl border border-zinc-800 bg-zinc-900/70 p-1">
                            {(
                                [
                                    ['chat', 'Chat'],
                                    ['routines', `Routines (${routines.length})`],
                                    ['memory', 'Memory'],
                                    ['tools', 'Tools & MCP'],
                                    ['approvals', `Approvals (${pendingApprovals})`],
                                    ['settings', 'Providers & Spend'],
                                ] as [WorkspaceTab, string][]
                            ).map(([value, label]) => (
                                <button
                                    key={value}
                                    type="button"
                                    onClick={() => setTab(value)}
                                    className={`rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                                        tab === value ? 'bg-white text-zinc-950' : 'text-zinc-400 hover:text-zinc-100'
                                    }`}
                                >
                                    {label}
                                </button>
                            ))}
                        </div>

                        {providerKeys.length === 0 && (
                            <button
                                type="button"
                                onClick={() => setTab('settings')}
                                className="rounded-lg border border-amber-500/30 bg-amber-500/10 px-3 py-1.5 text-xs font-medium text-amber-200 transition hover:bg-amber-500/20"
                            >
                                Add an OpenRouter or API key to enable replies
                            </button>
                        )}
                    </div>

                    {page.props.status && (
                        <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-200">
                            {page.props.status}
                        </div>
                    )}

                    {tab === 'chat' && (
                        <ChatPanel
                            bot={activeBot}
                            thread={activeThread}
                            messages={messages}
                            pendingApprovals={threadPendingApprovals}
                            streamingText={streamingText}
                            isStreaming={isStreaming}
                        />
                    )}

                    {tab === 'routines' && (
                        <RoutinesPanel
                            bot={activeBot}
                            routines={routines}
                            threads={threads}
                            routinesPaused={guardrails.routines_paused}
                        />
                    )}

                    {tab === 'memory' && <MemoryPanel bot={activeBot} botMemory={botMemory} userMd={userMd} />}

                    {tab === 'tools' && (
                        <IntegrationsPanel
                            bot={activeBot}
                            mcpInstances={mcpInstances}
                            mcpSecretKeys={mcpSecretKeys}
                            mcpOAuthStatus={mcpOAuthStatus}
                            botGrants={botGrants}
                            toolPolicies={toolPolicies}
                            allBuiltins={allBuiltins}
                        />
                    )}

                    {tab === 'approvals' && <ApprovalsPanel bot={activeBot} approvals={approvals} />}

                    {tab === 'settings' && (
                        <SettingsPanel
                            providerKeys={providerKeys}
                            pushSubscriptions={pushSubscriptions}
                            vapidPublicKey={page.props.vapidPublicKey ?? null}
                            ownerEmail={page.props.ownerEmail ?? null}
                            spend={spend}
                            guardrails={guardrails}
                        />
                    )}
                </main>
            </div>
        </>
    );
}
