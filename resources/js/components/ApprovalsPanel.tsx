import { Form } from '@inertiajs/react';
import type { Approval, Bot } from '@/types/pulse';

interface ApprovalsPanelProps {
    bot: Bot | null;
    approvals: Approval[];
}

export function ApprovalsPanel({ bot, approvals }: ApprovalsPanelProps) {
    const pendingCount = approvals.filter((item) => item.status === 'pending').length;

    return (
        <div className="flex flex-col gap-5">
            <section className="rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                <div className="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
                    <div>
                        <h2 className="text-sm font-semibold text-white">Durable Approval Gate</h2>
                        <p className="mt-1 text-xs text-zinc-400">
                            Tool calls marked Ask suspend in SQLite at zero worker cost until you approve or deny.
                        </p>
                    </div>

                    {bot && (
                        <Form action="/approvals" method="post">
                            {({ processing }) => (
                                <>
                                    <input type="hidden" name="bot_id" value={bot.id} />
                                    <input type="hidden" name="tool_name" value="slack.post_message" />
                                    <input
                                        type="hidden"
                                        name="tool_args_json"
                                        value={JSON.stringify({
                                            channel: '#updates',
                                            text: `Status check from ${bot.name}`,
                                        })}
                                    />
                                    <button
                                        type="submit"
                                        disabled={processing}
                                        className="rounded-xl bg-white px-4 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                                    >
                                        {processing ? 'Dispatching...' : `Test Approval (${bot.name})`}
                                    </button>
                                </>
                            )}
                        </Form>
                    )}
                </div>
            </section>

            <section className="flex flex-col gap-3">
                <div className="flex items-center justify-between">
                    <h3 className="text-xs font-semibold tracking-wider text-zinc-400 uppercase">Approval Queue</h3>
                    <span className="rounded-full bg-zinc-800 px-2.5 py-0.5 text-xs text-zinc-300">
                        {pendingCount} pending
                    </span>
                </div>

                {approvals.length === 0 ? (
                    <div className="rounded-2xl border border-dashed border-zinc-800 p-8 text-center text-sm text-zinc-500">
                        No approval requests yet.
                    </div>
                ) : (
                    <div className="flex flex-col gap-3">
                        {approvals.map((approval) => (
                            <div key={approval.id} className="rounded-2xl border border-zinc-800 bg-zinc-900/60 p-4">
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
                                    <div className="mt-3 flex flex-wrap items-center gap-2">
                                        <Form action={`/approvals/${approval.id}/decision`} method="post">
                                            {({ processing }) => (
                                                <>
                                                    <input type="hidden" name="decision" value="approved" />
                                                    <button
                                                        type="submit"
                                                        disabled={processing}
                                                        className="rounded-lg bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-emerald-400 disabled:opacity-50"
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
                                                        className="rounded-lg bg-sky-500 px-3.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-sky-400 disabled:opacity-50"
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
        </div>
    );
}
