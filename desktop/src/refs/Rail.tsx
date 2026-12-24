import { Bookmark, Sparkle } from "lucide-react";
import { type RefObject, useEffect, useRef, useState } from "react";
import { tr, trx } from "../i18n";
import type { Message } from "../ipc";
import { useStore } from "../store";
import { bookmarks, toggleBookmark } from "./store";

type Rows = (Message | Message[])[];

function summary(row: Message | Message[]) {
	if (Array.isArray(row)) return trx`${row.length} pasos de Luma`;
	if (row.role === "usage") return tr("Consumo del turno");
	return (
		row.body
			.slice(0, 200)
			.replace(/[*_`#>]+/g, "")
			.replace(/\s+/g, " ")
			.trim() || tr("Mensaje sin texto")
	);
}

const first = (row: Message | Message[]) => (Array.isArray(row) ? row[0] : row);

/** One mark per message beside the conversation. The ones on screen are lit.
 *  Pointing at one shows its start and lets the person keep it marked. */
export function Rail({
	box,
	rows,
}: {
	box: RefObject<HTMLDivElement | null>;
	rows: Rows;
}) {
	const thread = useStore((s) => s.thread) ?? "";
	const kept = new Set(bookmarks.use()[thread]);
	const [seen, setSeen] = useState<ReadonlySet<number>>(new Set());
	const [peek, setPeek] = useState<{ at: number; top: number } | null>(null);
	const leaving = useRef(0);
	const marks = rows.length > 90 ? rows.slice(-90) : rows;
	const skipped = rows.length - marks.length;
	useEffect(() => {
		const el = box.current;
		if (!el || rows.length < 3) return;
		const on = new Set<number>();
		const index = new Map([...el.children].map((c, i) => [c, i]));
		const watch = new IntersectionObserver(
			(entries) => {
				for (const e of entries) {
					const i = index.get(e.target) ?? 0;
					if (e.isIntersecting) on.add(i);
					else on.delete(i);
				}
				setSeen(new Set(on));
			},
			{ root: el },
		);
		for (const child of el.children) watch.observe(child);
		return () => watch.disconnect();
	}, [box, rows]);
	useEffect(() => () => clearTimeout(leaving.current), []);
	if (rows.length < 3) return null;
	const jump = (at: number) =>
		box.current?.children[at]?.scrollIntoView({ block: "center" });
	const stay = () => clearTimeout(leaving.current);
	const leave = () => {
		stay();
		leaving.current = window.setTimeout(() => setPeek(null), 220);
	};
	const shown = peek ? marks[peek.at] : undefined;
	const seq = shown ? first(shown).seq : 0;
	return (
		<>
			{/* The same messages are in reading order in the conversation itself. */}
			<div className="rail" aria-hidden="true" onPointerLeave={leave}>
				{marks.map((row, i) => (
					<button
						type="button"
						key={first(row).seq}
						tabIndex={-1}
						data-role={first(row).role}
						data-seen={seen.has(i + skipped)}
						data-kept={kept.has(first(row).seq)}
						onPointerEnter={(e) => {
							stay();
							const mark = e.currentTarget;
							setPeek({
								at: i,
								top:
									(mark.parentElement?.offsetTop ?? 0) +
									mark.offsetTop +
									mark.offsetHeight / 2,
							});
						}}
						onClick={() => jump(i + skipped)}
					/>
				))}
			</div>
			{shown && peek && (
				<div
					className="rail-peek glass"
					style={{ top: peek.top }}
					onPointerEnter={stay}
					onPointerLeave={leave}
				>
					<Sparkle />
					<button
						type="button"
						className="clip"
						onClick={() => jump(peek.at + skipped)}
					>
						{summary(shown)}
					</button>
					<button
						type="button"
						className="icon"
						aria-label={
							kept.has(seq) ? tr("Quitar marcador") : tr("Marcar mensaje")
						}
						aria-pressed={kept.has(seq)}
						onClick={() => toggleBookmark(thread, seq)}
					>
						<Bookmark />
					</button>
				</div>
			)}
		</>
	);
}
