import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';

interface MarkdownMessageProps {
    content: string;
}

export function MarkdownMessage({ content }: MarkdownMessageProps) {
    return (
        <div className="space-y-2.5 text-sm leading-relaxed text-zinc-100">
            <ReactMarkdown
                remarkPlugins={[remarkGfm]}
                components={{
                    h1: ({ children }) => (
                        <h1 className="mt-4 text-lg font-semibold text-white first:mt-0">{children}</h1>
                    ),
                    h2: ({ children }) => (
                        <h2 className="mt-3.5 text-base font-semibold text-white first:mt-0">{children}</h2>
                    ),
                    h3: ({ children }) => (
                        <h3 className="mt-3 text-sm font-semibold text-white first:mt-0">{children}</h3>
                    ),
                    h4: ({ children }) => (
                        <h4 className="mt-2.5 text-xs font-semibold tracking-wide text-zinc-200 uppercase first:mt-0">
                            {children}
                        </h4>
                    ),
                    p: ({ children }) => <p className="leading-relaxed">{children}</p>,
                    a: ({ href, children }) => (
                        <a
                            href={href}
                            target="_blank"
                            rel="noopener noreferrer"
                            className="text-emerald-300 underline decoration-emerald-500/50 underline-offset-2 transition hover:text-emerald-200"
                        >
                            {children}
                        </a>
                    ),
                    ul: ({ children }) => <ul className="list-disc space-y-1 pl-5">{children}</ul>,
                    ol: ({ children }) => <ol className="list-decimal space-y-1 pl-5">{children}</ol>,
                    li: ({ children }) => <li className="leading-relaxed">{children}</li>,
                    strong: ({ children }) => <strong className="font-semibold text-white">{children}</strong>,
                    blockquote: ({ children }) => (
                        <blockquote className="border-l-2 border-zinc-700 pl-3 text-zinc-300 italic">
                            {children}
                        </blockquote>
                    ),
                    hr: () => <hr className="my-3 border-zinc-800" />,
                    pre: ({ children }) => (
                        <pre className="overflow-x-auto rounded-xl border border-zinc-800 bg-zinc-900/90 p-3 font-mono text-xs text-zinc-200">
                            {children}
                        </pre>
                    ),
                    code: ({ className, children }) => {
                        const isBlock = Boolean(className);
                        if (isBlock) {
                            return <code className="font-mono text-xs text-zinc-200">{children}</code>;
                        }
                        return (
                            <code className="rounded bg-zinc-800/90 px-1.5 py-0.5 font-mono text-[12px] text-sky-200">
                                {children}
                            </code>
                        );
                    },
                    table: ({ children }) => (
                        <div className="overflow-x-auto">
                            <table className="w-full border-collapse text-left text-xs">{children}</table>
                        </div>
                    ),
                    thead: ({ children }) => (
                        <thead className="border-b border-zinc-800 text-zinc-300">{children}</thead>
                    ),
                    th: ({ children }) => <th className="px-2.5 py-1.5 font-semibold">{children}</th>,
                    td: ({ children }) => <td className="border-t border-zinc-800/70 px-2.5 py-1.5">{children}</td>,
                }}
            >
                {content}
            </ReactMarkdown>
        </div>
    );
}
