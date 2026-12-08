import { Form } from '@inertiajs/react';
import type { Bot, BotMemory } from '@/types/pulse';

interface MemoryPanelProps {
    bot: Bot | null;
    botMemory: BotMemory | null;
    userMd: string;
}

export function MemoryPanel({ bot, botMemory, userMd }: MemoryPanelProps) {
    return (
        <div className="grid gap-5 lg:grid-cols-2">
            {bot && botMemory && (
                <Form
                    key={bot.slug}
                    action={`/bots/${bot.id}/memory`}
                    method="put"
                    className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5"
                >
                    {({ processing }) => (
                        <>
                            <div className="flex items-center justify-between">
                                <div>
                                    <h2 className="text-sm font-semibold text-white">
                                        {bot.avatar_emoji} {bot.name} Memory Files
                                    </h2>
                                    <p className="text-xs text-zinc-400">
                                        Stored in <code>storage/agents/bots/{bot.slug}/</code>
                                    </p>
                                </div>
                                <button
                                    type="submit"
                                    disabled={processing}
                                    className="rounded-lg bg-white px-3.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                                >
                                    {processing ? 'Saving...' : 'Save Bot Memory'}
                                </button>
                            </div>

                            <label className="flex flex-col gap-1.5">
                                <span className="text-xs font-medium text-zinc-300">SOUL.md (Persona & Rules)</span>
                                <textarea
                                    name="soul_md"
                                    defaultValue={botMemory.soul_md}
                                    rows={9}
                                    className="rounded-xl border border-zinc-800 bg-zinc-950 p-3 font-mono text-xs leading-relaxed text-zinc-100 focus:border-zinc-600 focus:outline-none"
                                />
                            </label>

                            <label className="flex flex-col gap-1.5">
                                <span className="text-xs font-medium text-zinc-300">
                                    MEMORY.md (Curated Long-Term Context)
                                </span>
                                <textarea
                                    name="memory_md"
                                    defaultValue={botMemory.memory_md}
                                    rows={9}
                                    className="rounded-xl border border-zinc-800 bg-zinc-950 p-3 font-mono text-xs leading-relaxed text-zinc-100 focus:border-zinc-600 focus:outline-none"
                                />
                            </label>
                        </>
                    )}
                </Form>
            )}

            <Form
                action="/memory/user"
                method="put"
                className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5"
            >
                {({ processing }) => (
                    <>
                        <div className="flex items-center justify-between">
                            <div>
                                <h2 className="text-sm font-semibold text-white">Shared Owner Profile</h2>
                                <p className="text-xs text-zinc-400">
                                    Stored in <code>storage/agents/USER.md</code> (visible to all bots)
                                </p>
                            </div>
                            <button
                                type="submit"
                                disabled={processing}
                                className="rounded-lg bg-white px-3.5 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                            >
                                {processing ? 'Saving...' : 'Save USER.md'}
                            </button>
                        </div>

                        <textarea
                            name="content"
                            defaultValue={userMd}
                            rows={20}
                            className="flex-1 rounded-xl border border-zinc-800 bg-zinc-950 p-3 font-mono text-xs leading-relaxed text-zinc-100 focus:border-zinc-600 focus:outline-none"
                        />
                    </>
                )}
            </Form>
        </div>
    );
}
