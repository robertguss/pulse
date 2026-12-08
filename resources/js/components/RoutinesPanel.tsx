import { Form, Link, router } from '@inertiajs/react';
import { useState } from 'react';
import type { Bot, Routine, Thread } from '@/types/pulse';

interface RoutinesPanelProps {
    bot: Bot | null;
    routines: Routine[];
    threads: Thread[];
    routinesPaused: boolean;
}

const SCHEDULE_PRESETS = [
    'every weekday at 8:00 AM',
    'daily at 9:00 PM',
    'every friday at 4:30 PM',
    'every 30 minutes',
    'monthly on the 1st at 9:00 AM',
];

const COMMON_TIMEZONES = [
    'America/New_York',
    'America/Chicago',
    'America/Denver',
    'America/Los_Angeles',
    'UTC',
    'Europe/London',
    'Europe/Berlin',
    'Asia/Tokyo',
];

function formatRoutineTime(value: string | null, timeZone: string): string {
    if (!value) return 'Never';
    const parsed = new Date(value);
    if (Number.isNaN(parsed.getTime())) return value;
    try {
        return new Intl.DateTimeFormat(undefined, {
            dateStyle: 'medium',
            timeStyle: 'short',
            timeZone,
        }).format(parsed);
    } catch {
        return parsed.toLocaleString();
    }
}

export function RoutinesPanel({ bot, routines, threads, routinesPaused }: RoutinesPanelProps) {
    const detectedTimezone = Intl.DateTimeFormat().resolvedOptions().timeZone || 'America/New_York';
    const timezoneOptions = COMMON_TIMEZONES.includes(detectedTimezone)
        ? COMMON_TIMEZONES
        : [detectedTimezone, ...COMMON_TIMEZONES];

    const [scheduleText, setScheduleText] = useState('every weekday at 8:00 AM');

    if (!bot) {
        return (
            <div className="rounded-2xl border border-zinc-800 bg-zinc-900/60 p-6 text-sm text-zinc-400">
                Select a bot to configure scheduled routines.
            </div>
        );
    }

    return (
        <div className="flex flex-col gap-4">
            {routinesPaused && (
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-xs text-rose-200">
                    <span>Emergency kill switch is active: scheduled routines and manual triggers are paused.</span>
                    <button
                        type="button"
                        onClick={() => router.post('/settings/kill-switch', {}, { preserveScroll: true })}
                        className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-emerald-400"
                    >
                        Resume Routines
                    </button>
                </div>
            )}

            <div className="grid gap-5 lg:grid-cols-2">
                <section className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                    <div>
                        <h2 className="text-sm font-semibold text-white">New Routine for {bot.name}</h2>
                        <p className="mt-1 text-xs text-zinc-400">
                            Each run opens a fresh thread under this bot using its own memory, MCP grants, and tool
                            policies.
                        </p>
                    </div>

                    <Form
                        action={`/bots/${bot.id}/routines`}
                        method="post"
                        resetOnSuccess
                        onSuccess={() => setScheduleText('every weekday at 8:00 AM')}
                        className="flex flex-col gap-3 rounded-xl border border-zinc-800 bg-zinc-950 p-4"
                    >
                        {({ errors, processing }) => (
                            <>
                                <div className="flex flex-col gap-1">
                                    <label className="text-[11px] font-medium text-zinc-400">Routine name</label>
                                    <input
                                        name="name"
                                        placeholder="Morning Work Triage"
                                        required
                                        className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                    />
                                    {errors.name && <p className="text-xs text-rose-400">{errors.name}</p>}
                                </div>

                                <div className="grid gap-2.5 sm:grid-cols-5">
                                    <div className="flex flex-col gap-1 sm:col-span-3">
                                        <label className="text-[11px] font-medium text-zinc-400">
                                            Schedule (plain English or 5-field cron)
                                        </label>
                                        <input
                                            name="schedule_text"
                                            value={scheduleText}
                                            onChange={(event) => setScheduleText(event.target.value)}
                                            placeholder="every weekday at 8:00 AM"
                                            required
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                        />
                                    </div>
                                    <div className="flex flex-col gap-1 sm:col-span-2">
                                        <label className="text-[11px] font-medium text-zinc-400">Timezone</label>
                                        <select
                                            name="timezone"
                                            defaultValue={detectedTimezone}
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-2 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                        >
                                            {timezoneOptions.map((tz) => (
                                                <option key={tz} value={tz}>
                                                    {tz}
                                                </option>
                                            ))}
                                        </select>
                                    </div>
                                </div>
                                {errors.schedule_text && (
                                    <p className="text-xs text-rose-400">{errors.schedule_text}</p>
                                )}

                                <div className="flex flex-wrap gap-1.5">
                                    {SCHEDULE_PRESETS.map((preset) => (
                                        <button
                                            key={preset}
                                            type="button"
                                            onClick={() => setScheduleText(preset)}
                                            className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1 text-[11px] text-zinc-300 transition hover:border-zinc-700 hover:text-white"
                                        >
                                            {preset}
                                        </button>
                                    ))}
                                </div>

                                <div className="flex flex-col gap-1">
                                    <label className="text-[11px] font-medium text-zinc-400">Prompt</label>
                                    <textarea
                                        name="prompt"
                                        rows={4}
                                        placeholder="Check my unread work mentions, summarize blockers, and list today's top 3 priorities."
                                        required
                                        className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                    />
                                    {errors.prompt && <p className="text-xs text-rose-400">{errors.prompt}</p>}
                                </div>

                                <div className="grid gap-2 sm:grid-cols-2">
                                    <div className="flex flex-col gap-1">
                                        <label className="text-[11px] font-medium text-zinc-400">
                                            Provider override (optional)
                                        </label>
                                        <select
                                            name="provider_override"
                                            defaultValue=""
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-2 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                        >
                                            <option value="">Use bot default ({bot.default_provider})</option>
                                            <option value="openrouter">OpenRouter</option>
                                            <option value="anthropic">Anthropic</option>
                                            <option value="openai">OpenAI</option>
                                            <option value="google">Google Gemini</option>
                                            <option value="custom">Custom</option>
                                        </select>
                                    </div>
                                    <div className="flex flex-col gap-1">
                                        <label className="text-[11px] font-medium text-zinc-400">
                                            Model override (optional)
                                        </label>
                                        <input
                                            name="model_override"
                                            placeholder={bot.default_model}
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                        />
                                    </div>
                                </div>

                                <button
                                    type="submit"
                                    disabled={processing}
                                    className="mt-1 rounded-lg bg-white px-4 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                                >
                                    {processing ? 'Saving...' : 'Create Routine'}
                                </button>
                            </>
                        )}
                    </Form>
                </section>

                <section className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                    <div className="flex items-center justify-between gap-2">
                        <div>
                            <h2 className="text-sm font-semibold text-white">Scheduled Routines</h2>
                            <p className="mt-1 text-xs text-zinc-400">
                                Dispatched every minute by the scheduler with overlap protection.
                            </p>
                        </div>
                        <span className="rounded-full border border-zinc-700 bg-zinc-950 px-2.5 py-1 text-[11px] text-zinc-300">
                            {routines.filter((item) => item.enabled).length} active
                        </span>
                    </div>

                    {routines.length === 0 ? (
                        <div className="rounded-xl border border-dashed border-zinc-800 bg-zinc-950/60 p-6 text-center text-xs text-zinc-500">
                            No routines configured for {bot.name} yet.
                        </div>
                    ) : (
                        <div className="flex flex-col gap-3">
                            {routines.map((routine) => {
                                const recentRuns = threads
                                    .filter((thread) => thread.routine_id === routine.id)
                                    .slice(0, 3);

                                return (
                                    <div
                                        key={routine.id}
                                        className="flex flex-col gap-3 rounded-xl border border-zinc-800 bg-zinc-950 p-4"
                                    >
                                        <div className="flex flex-wrap items-start justify-between gap-2">
                                            <div className="min-w-0">
                                                <div className="flex items-center gap-2">
                                                    <h3 className="truncate text-sm font-medium text-white">
                                                        {routine.name}
                                                    </h3>
                                                    <span
                                                        className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                                                            routine.enabled
                                                                ? 'bg-emerald-500/15 text-emerald-300 ring-1 ring-emerald-500/30'
                                                                : 'bg-zinc-800 text-zinc-400'
                                                        }`}
                                                    >
                                                        {routine.enabled ? 'Active' : 'Paused'}
                                                    </span>
                                                </div>
                                                <p className="mt-1 text-xs text-zinc-300">
                                                    {routine.schedule_text}{' '}
                                                    <span className="font-mono text-[11px] text-zinc-500">
                                                        ({routine.schedule_cron} · {routine.timezone})
                                                    </span>
                                                </p>
                                            </div>

                                            <div className="flex shrink-0 items-center gap-1.5">
                                                <button
                                                    type="button"
                                                    onClick={() => router.post(`/routines/${routine.id}/runs`)}
                                                    className="rounded-lg bg-white px-2.5 py-1 text-[11px] font-semibold text-zinc-950 transition hover:bg-zinc-200"
                                                >
                                                    Run Now
                                                </button>
                                                <button
                                                    type="button"
                                                    onClick={() =>
                                                        router.patch(
                                                            `/routines/${routine.id}`,
                                                            { enabled: !routine.enabled },
                                                            { preserveScroll: true },
                                                        )
                                                    }
                                                    className="rounded-lg border border-zinc-700 bg-zinc-900 px-2.5 py-1 text-[11px] font-medium text-zinc-200 transition hover:bg-zinc-800"
                                                >
                                                    {routine.enabled ? 'Pause' : 'Resume'}
                                                </button>
                                                <button
                                                    type="button"
                                                    onClick={() =>
                                                        router.delete(`/routines/${routine.id}`, {
                                                            preserveScroll: true,
                                                        })
                                                    }
                                                    className="rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1 text-[11px] font-medium text-rose-300 transition hover:bg-rose-500/20"
                                                >
                                                    Delete
                                                </button>
                                            </div>
                                        </div>

                                        <p className="line-clamp-3 whitespace-pre-wrap rounded-lg bg-zinc-900/70 px-3 py-2 text-xs text-zinc-300">
                                            {routine.prompt}
                                        </p>

                                        <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-zinc-400">
                                            <span>
                                                Next:{' '}
                                                <strong className="font-medium text-zinc-200">
                                                    {routine.enabled
                                                        ? formatRoutineTime(routine.next_run_at, routine.timezone)
                                                        : 'Paused'}
                                                </strong>
                                            </span>
                                            <span>
                                                Last:{' '}
                                                <strong className="font-medium text-zinc-200">
                                                    {formatRoutineTime(routine.last_run_at, routine.timezone)}
                                                </strong>
                                            </span>
                                            {(routine.provider_override || routine.model_override) && (
                                                <span className="rounded bg-zinc-900 px-1.5 py-0.5 font-mono text-[10px] text-sky-300">
                                                    {routine.provider_override ?? bot.default_provider}/
                                                    {routine.model_override ?? bot.default_model}
                                                </span>
                                            )}
                                        </div>

                                        {recentRuns.length > 0 && (
                                            <div className="flex flex-wrap items-center gap-1.5 border-t border-zinc-800/80 pt-2.5">
                                                <span className="text-[10px] tracking-wider text-zinc-500 uppercase">
                                                    Recent runs:
                                                </span>
                                                {recentRuns.map((runThread) => (
                                                    <Link
                                                        key={runThread.id}
                                                        href={`/?bot=${bot.slug}&thread=${runThread.id}&tab=chat`}
                                                        className="inline-flex items-center gap-1.5 rounded-md border border-zinc-800 bg-zinc-900 px-2 py-0.5 text-[11px] text-zinc-300 transition hover:border-zinc-700 hover:text-white"
                                                    >
                                                        <span className="max-w-44 truncate">{runThread.title}</span>
                                                        {runThread.status === 'running' && (
                                                            <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-sky-400" />
                                                        )}
                                                        {runThread.status === 'awaiting_approval' && (
                                                            <span className="h-1.5 w-1.5 rounded-full bg-amber-400" />
                                                        )}
                                                    </Link>
                                                ))}
                                            </div>
                                        )}
                                    </div>
                                );
                            })}
                        </div>
                    )}
                </section>
            </div>
        </div>
    );
}
