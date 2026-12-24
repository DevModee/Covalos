import { CircleDot, GitPullRequest, SquareArrowOutUpRight } from "lucide-react";
import { useRef, useState } from "react";
import { tr, trx } from "../i18n";
import { ask, here, say, useStore } from "../store";
import { type Item, type Kind, refs } from "./ipc";

const names = {
	pr: ["Pull requests", tr("No hay pull requests abiertos."), GitPullRequest],
	issue: ["Issues", tr("No hay issues abiertos."), CircleDot],
} as const;

/** The open pull requests or issues of the project. One goes to Luma or to the browser. */
export function GitHub({ kind }: { kind: Kind }) {
	const [title, empty, Icon] = names[kind];
	const epoch = useStore((s) => s.view?.epoch);
	const [list, setList] = useState<Item[] | null>(null);
	const [error, setError] = useState("");
	const asked = useRef({ epoch: -1, at: 0 });
	const panel = useRef<HTMLDivElement>(null);
	const id = `github-${kind}`;
	async function load() {
		const last = asked.current;
		if (last.epoch === epoch && Date.now() - last.at < 60_000 && !error) return;
		if (last.epoch !== epoch) setList(null);
		asked.current = { epoch: epoch ?? -1, at: Date.now() };
		setError("");
		try {
			const items = await here((e) => refs.items(e, kind));
			if (items) setList(items);
		} catch (e) {
			setError(String(e));
		}
	}
	return (
		<>
			<button
				type="button"
				className="icon"
				popoverTarget={id}
				aria-label={title}
				title={title}
			>
				<Icon />
			</button>
			<div
				className="menu glass github"
				id={id}
				role="dialog"
				aria-label={title}
				popover="auto"
				ref={panel}
				onToggle={(e) => {
					if (e.newState === "open") void load();
				}}
			>
				<h4>{title}</h4>
				{error ? (
					<p role="alert">{error}</p>
				) : !list ? (
					<p role="status">{tr("Consultando GitHub…")}</p>
				) : !list.length ? (
					<p>{empty}</p>
				) : (
					<ul>
						{list.map((i) => (
							<li key={i.number}>
								<button
									type="button"
									title={tr("Pasárselo a Luma")}
									onClick={() => {
										panel.current?.hidePopover();
										ask({
											label: `${kind === "pr" ? "PR" : "Issue"} #${i.number}`,
											lang: "",
											text: `${i.title}\n${i.url}`,
										});
									}}
								>
									<span className="clip">{i.title}</span>
									<small className="clip">
										#{i.number}
										{i.author?.login && ` · ${i.author.login}`}
										{i.isDraft && " · borrador"}
									</small>
								</button>
								<button
									type="button"
									className="icon"
									aria-label={trx`Abrir #${i.number} en el navegador`}
									title={tr("Abrir en el navegador")}
									onClick={() =>
										void here((e) => refs.openItem(e, kind, i.number)).catch(
											say,
										)
									}
								>
									<SquareArrowOutUpRight />
								</button>
							</li>
						))}
					</ul>
				)}
			</div>
		</>
	);
}
