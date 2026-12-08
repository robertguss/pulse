import { Form, Head, router, usePage } from '@inertiajs/react';
import { useConnectionStatus, useEcho } from '@laravel/echo-react';
import { useState } from 'react';

interface Bot {
    id: number;
    slug: string;
    name: string;
    description: string | null;
    avatar_emoji: string;
    default_provider: string;
    default_model: string;
}

interface Approval {
    id: number;
    bot_id: number;
    workflow_run_id: string;
    tool_name: string;
    tool_args_json: string;
    status: 'pending' | 'approved' | 'denied';
    decided_at: string | null;
    created_at: string;
    bot?: Bot;
}

interface Props {
    bots: Bot[];
    approvals: Approval[];
}

export default function Dashboard({ bots, approvals }: Props) {
    const page = usePage<{ status?: string | null }>();
    const connectionStatus = useConnectionStatus();
    const [selectedBotId, setSelectedBotId] = useState<number | null>(bots[0]?.id ?? null);
    const [showNewBotForm, setShowNewBotForm] = useState(false);

    useEcho('pulse.workspace', ['ApprovalRequested', 'ApprovalResolved'], () => {
        router.reload({ only: ['approvals'] });
    });

    const selectedBot = bots.find((bot) => bot.id === selectedBotId) ?? bots[0] ?? null;
    const pendingCount = approvals.filter((item) => item.status === 'pending').length;

    const statusBadgeClass =
        connectionStatus === 'connected'
            ? 'bg-emerald-500/15 text-emerald-300 ring-emerald-500/30'
            : 'bg-amber-500/15 text-amber-300 ring-amber-500/30';

    return (
        <>
            <Head title="Pulse" />
            <div className="flex min-h-screen flex-col bg-zinc-950 text-zinc-100 md:flex-row">
                <aside className="flex w-full shrink-0 flex-col border-b border-zinc-800 bg-zinc-900/70 p-4 md:w-72 md:border-r md:border-b-0">
                    <div className="flex items-center justify-between gap-2 pb-4">
                        <div>
                            <h1 className="text-lg font-semibold tracking-tight text-white">Pulse</h1>
                            <p className="text-xs text-zinc-400">Personal Agent Control</p>
                        </div>
                        <span
                            className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium ring-1 ${statusBadgeClass}`}
                        >
                            <span className="h-1.5 w-1.5 rounded-full bg-current" />
                            {connectionStatus}
                        </span>
                    </div>

                    <div className="flex items-center justify-between py-2">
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
                            className="mb-4 flex flex-col gap-2 rounded-xl border border-zinc-800 bg-zinc-950 p-3"
                        >
                            {({ errors, processing }) => (
                                <>
                                    <input
                                        name="name"
                                        placeholder="Bot name"
                                        required
                                        className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-sm text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                    />
                                    {errors.name && <p className="text-xs text-rose-400">{errors.name}</p>}
                                    <input
                                        name="slug"
                                        placeholder="slug (e.g. work)"
                                        required
                                        className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-sm text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                    />
                                    {errors.slug && <p className="text-xs text-rose-400">{errors.slug}</p>}
                                    <input
                                        name="avatar_emoji"
                                        defaultValue="🤖"
                                        required
                                        className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-sm text-white focus:border-zinc-600 focus:outline-none"
                                    />
                                    <input
                                        name="description"
                                        placeholder="Short role description"
                                        className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-sm text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                    />
                                    <input type="hidden" name="default_provider" value="openrouter" />
                                    <input
                                        name="default_model"
                                        defaultValue="anthropic/claude-sonnet-4"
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
                            const active = selectedBot?.id === bot.id;

                            return (
                                <button
                                    key={bot.id}
                                    type="button"
                                    onClick={() => setSelectedBotId(bot.id)}
                                    className={`flex items-start gap-3 rounded-xl px-3 py-2.5 text-left transition ${
                                        active
                                            ? 'bg-zinc-800 text-white ring-1 ring-zinc-700'
                                            : 'text-zinc-300 hover:bg-zinc-800/50'
                                    }`}
                                >
                                    <span className="text-lg leading-none">{bot.avatar_emoji}</span>
                                    <div className="min-w-0 flex-1">
                                        <div className="truncate text-sm font-medium">{bot.name}</div>
                                        <div className="truncate text-xs text-zinc-400">{bot.default_model}</div>
                                    </div>
                                </button>
                            );
                        })}
                        {bots.length === 0 && (
                            <p className="rounded-xl border border-dashed border-zinc-800 p-3 text-xs text-zinc-500">
                                No bots yet. Create your first specialist bot above.
                            </p>
                        )}
                    </nav>
                </aside>

                <main className="flex flex-1 flex-col gap-6 p-5 md:p-8">
                    {page.props.status && (
                        <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-4 py-2.5 text-sm text-emerald-200">
                            {page.props.status}
                        </div>
                    )}

                    <section className="rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                        <div className="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
                            <div>
                                <h2 className="text-base font-semibold text-white">
                                    {selectedBot
                                        ? `${selectedBot.avatar_emoji} ${selectedBot.name}`
                                        : 'Select a specialist bot'}
                                </h2>
                                <p className="mt-1 text-sm text-zinc-400">
                                    {selectedBot?.description ??
                                        'Durable approvals, isolated memory, and MCP tools run per bot.'}
                                </p>
                            </div>

                            {selectedBot && (
                                <Form action="/approvals" method="post">
                                    {({ processing }) => (
                                        <>
                                            <input type="hidden" name="bot_id" value={selectedBot.id} />
                                            <input type="hidden" name="tool_name" value="slack.post_message" />
                                            <input
                                                type="hidden"
                                                name="tool_args_json"
                                                value={JSON.stringify({
                                                    channel: '#updates',
                                                    text: `Status check from ${selectedBot.name}`,
                                                })}
                                            />
                                            <button
                                                type="submit"
                                                disabled={processing}
                                                className="rounded-xl bg-white px-4 py-2 text-sm font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                                            >
                                                {processing ? 'Dispatching...' : 'Test Approval Workflow'}
                                            </button>
                                        </>
                                    )}
                                </Form>
                            )}
                        </div>
                    </section>

                    <section className="flex flex-col gap-3">
                        <div className="flex items-center justify-between">
                            <h3 className="text-sm font-semibold tracking-wide text-zinc-300 uppercase">
                                Approval Queue
                            </h3>
                            <span className="rounded-full bg-zinc-800 px-2.5 py-0.5 text-xs text-zinc-300">
                                {pendingCount} pending
                            </span>
                        </div>

                        {approvals.length === 0 ? (
                            <div className="rounded-2xl border border-dashed border-zinc-800 p-8 text-center text-sm text-zinc-500">
                                No approval requests yet. Trigger a test approval workflow above to verify SQLite, Queue
                                Workers, Durable Workflows, and Reverb live updates.
                            </div>
                        ) : (
                            <div className="flex flex-col gap-3">
                                {approvals.map((approval) => (
                                    <div
                                        key={approval.id}
                                        className="rounded-2xl border border-zinc-800 bg-zinc-900/60 p-4"
                                    >
                                        <div className="flex flex-wrap items-center justify-between gap-2">
                                            <div className="flex items-center gap-2">
                                                <span className="text-base">{approval.bot?.avatar_emoji ?? '🤖'}</span>
                                                <span className="text-sm font-semibold text-white">
                                                    {approval.bot?.name ?? `Bot #${approval.bot_id}`}
                                                </span>
                                                <code className="rounded bg-zinc-800 px-2 py-0.5 text-xs text-sky-300">
                                                    {approval.tool_name}
                                                </code>
                                            </div>
                                            <span
                                                className={`rounded-full px-2.5 py-0.5 text-xs font-medium capitalize ${
                                                    approval.status === 'pending'
                                                        ? 'bg-amber-500/15 text-amber-300'
                                                        : approval.status === 'approved'
                                                          ? 'bg-emerald-500/15 text-emerald-300'
                                                          : 'bg-rose-500/15 text-rose-300'
                                                }`}
                                            >
                                                {approval.status}
                                            </span>
                                        </div>

                                        <pre className="mt-3 overflow-x-auto rounded-xl bg-zinc-950 p-3 text-xs text-zinc-300">
                                            {approval.tool_args_json}
                                        </pre>

                                        {approval.status === 'pending' && (
                                            <div className="mt-3 flex items-center gap-2">
                                                <Form action={`/approvals/${approval.id}/decision`} method="post">
                                                    {({ processing }) => (
                                                        <>
                                                            <input type="hidden" name="decision" value="approved" />
                                                            <button
                                                                type="submit"
                                                                disabled={processing}
                                                                className="rounded-lg bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-emerald-400 disabled:opacity-50"
                                                            >
                                                                Approve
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
                                                                className="rounded-lg bg-zinc-800 px-3.5 py-1.5 text-xs font-semibold text-rose-300 transition hover:bg-zinc-700 disabled:opacity-50"
                                                            >
                                                                Deny
                                                            </button>
                                                        </>
                                                    )}
                                                </Form>
                                            </div>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </section>
                </main>
            </div>
        </>
    );
}
