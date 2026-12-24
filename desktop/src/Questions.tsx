import { ArrowUp, MessageCircleQuestionMark } from "lucide-react";
import { useEffect, useState } from "react";
import { tr, trx } from "./i18n";
import { ipc, type Permission } from "./ipc";
import type { Question } from "./message";
import { get, here, say, send, useStore } from "./store";

type Props = { list: Question[] } & (
	| { seq: number; live?: undefined }
	| { live: Permission; seq?: undefined }
);

type Draft = {
	picked: Record<number, number[]>;
	own: Record<number, string>;
};
// Follow the request across chat switches without persisting private replies.
const drafts = new WeakMap<Permission, Draft>();

/** A live question resumes its original turn. Only a final text question starts a new one. */
export function Questions({ list, seq, live }: Props) {
	const canSend = useStore(
		(s) =>
			s.threads.find((t) => t.id === s.thread)?.status !== "running" &&
			!s.messages?.some(
				(m) => m.seq > (seq ?? 0) && (m.role === "user" || m.role === "agent"),
			),
	);
	const open = !!live || canSend;
	const [picked, pick] = useState<Draft["picked"]>(
		() => (live && drafts.get(live)?.picked) ?? {},
	);
	const [own, setOwn] = useState<Draft["own"]>(
		() => (live && drafts.get(live)?.own) ?? {},
	);
	useEffect(() => {
		if (live) drafts.set(live, { picked, own });
	}, [live, picked, own]);
	const [busy, setBusy] = useState(false);
	const selected = (i: number) => picked[i] ?? (live ? [] : [0]);
	const answers = list.map((q, i) =>
		own[i]?.trim()
			? [own[i].trim()]
			: selected(i)
					.map((n) => q.options[n])
					.filter(Boolean),
	);
	const ready = answers.every((a) => a.length);
	async function go(cancel = false) {
		if ((!ready && !cancel) || busy || !open) return;
		setBusy(true);
		try {
			if (live) {
				if (get().thread !== live.thread || !get().permissions.includes(live))
					return;
				await here((epoch) =>
					ipc.answer(
						epoch,
						live.thread,
						live.request.id,
						!cancel,
						cancel ? undefined : answers,
					),
				);
			} else {
				await send(
					[
						tr("Hacelo completo con esto:"),
						...list.map((q, i) => `- ${q.text} ${answers[i][0]}`),
					].join("\n"),
				);
			}
		} catch (e) {
			say(e);
		} finally {
			setBusy(false);
		}
	}
	return (
		<form
			className="questions"
			data-open={open}
			onSubmit={(e) => {
				e.preventDefault();
				void go();
			}}
		>
			<h4 role={live ? "status" : undefined}>
				<MessageCircleQuestionMark aria-hidden="true" />
				{live
					? tr("Esperando respuesta")
					: list.length === 1
						? tr("Una pregunta antes")
						: tr("Unas preguntas antes")}
			</h4>
			{list.map((q, i) => (
				<fieldset key={q.text} disabled={!open || busy}>
					<legend>{q.text}</legend>
					<div>
						{q.options.map((option, n) => (
							<button
								type="button"
								key={option}
								aria-pressed={
									open && !own[i]?.trim() && selected(i).includes(n)
								}
								onClick={() => {
									const values = selected(i);
									const many = live?.request.questions?.[i].multiple;
									pick({
										...picked,
										[i]: many
											? values.includes(n)
												? values.filter((v) => v !== n)
												: [...values, n]
											: [n],
									});
									setOwn({ ...own, [i]: "" });
								}}
							>
								{option}
								{live?.request.questions?.[i].descriptions[n] && (
									<small>{live.request.questions[i].descriptions[n]}</small>
								)}
							</button>
						))}
						{open && (
							<input
								value={own[i] ?? ""}
								maxLength={300}
								aria-label={trx`Otra respuesta: ${q.text}`}
								placeholder={
									q.options.length ? tr("Otra…") : tr("Tu respuesta")
								}
								onChange={(e) => setOwn({ ...own, [i]: e.target.value })}
							/>
						)}
					</div>
				</fieldset>
			))}
			{open && (
				<footer>
					{live ? (
						<button
							type="button"
							className="button"
							disabled={busy}
							onClick={() => void go(true)}
						>
							{tr("Omitir")}
						</button>
					) : (
						<small>
							{list.every((q) => q.options.length)
								? tr("Ya está marcado lo que recomienda.")
								: tr("Escribí tu respuesta.")}
						</small>
					)}
					<button
						type="submit"
						className="button primary"
						disabled={!ready || busy}
					>
						{live ? tr("Responder") : tr("Hacerlo")}
						<ArrowUp />
					</button>
				</footer>
			)}
		</form>
	);
}
