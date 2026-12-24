import { Fragment, memo, type ReactNode } from "react";
import { get, openFile, say } from "./store";
import { CommandButton, runCommand } from "./workspace/commands";

const FILE = /^(?:[\w@.-]+\/)*[\w@.-]+\.[a-z]\w{0,7}(?::\d+)?$/i;

/** Inline code, bold and file names. Everything stays text, so model output can never add markup. */
function inline(text: string): ReactNode[] {
	return text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/).map((part, i) => {
		const key = `${i}${part.length}`;
		if (part.length > 2 && part.startsWith("`")) {
			const code = part.slice(1, -1);
			return FILE.test(code) ? (
				<button
					type="button"
					key={key}
					className="path"
					onClick={() => {
						const epoch = get().view?.epoch;
						if (epoch !== undefined && /:\d+$/.test(code))
							void runCommand(epoch, {
								version: 1,
								command: { kind: "open", target: code },
							}).catch(say);
						else void openFile(code);
					}}
				>
					{code}
				</button>
			) : (
				<code key={key}>{code}</code>
			);
		}
		if (part.length > 4 && part.startsWith("**"))
			return <strong key={key}>{part.slice(2, -2)}</strong>;
		return <Fragment key={key}>{part}</Fragment>;
	});
}

export const Markdown = memo(function Markdown({ text }: { text: string }) {
	const out: ReactNode[] = [];
	const lines = text.split("\n");
	for (let i = 0; i < lines.length; ) {
		const line = lines[i];
		const key = i;
		if (/^\s*```/.test(line)) {
			const code = [];
			for (i++; i < lines.length && !/^\s*```/.test(lines[i]); i++)
				code.push(lines[i]);
			const request = i < lines.length && line.trim() === "```covalos";
			i++;
			out.push(
				request ? (
					<CommandButton key={key} source={code.join("\n")} />
				) : (
					<pre key={key}>{code.join("\n")}</pre>
				),
			);
		} else if (/^#{1,6}\s/.test(line)) {
			out.push(<h2 key={key}>{inline(line.replace(/^#+\s+/, ""))}</h2>);
			i++;
		} else if (/^\s*([-*]|\d+[.)])\s/.test(line)) {
			const items: ReactNode[] = [];
			const Tag = /^\s*\d/.test(line) ? "ol" : "ul";
			for (; i < lines.length && /^\s*([-*]|\d+[.)])\s/.test(lines[i]); i++)
				items.push(
					<li key={i}>
						{inline(lines[i].replace(/^\s*([-*]|\d+[.)])\s+/, ""))}
					</li>,
				);
			out.push(<Tag key={key}>{items}</Tag>);
		} else if (line.trim()) {
			const words = [];
			for (
				;
				i < lines.length &&
				lines[i].trim() &&
				!/^\s*(```|#{1,6}\s|[-*]\s|\d+[.)]\s)/.test(lines[i]);
				i++
			)
				words.push(lines[i]);
			out.push(<p key={key}>{inline(words.join("\n"))}</p>);
		} else i++;
	}
	return out;
});
