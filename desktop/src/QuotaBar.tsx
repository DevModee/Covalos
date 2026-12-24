import type { CSSProperties } from "react";
import { left } from "./format";
import { tr, trx } from "./i18n";
import type { Limit } from "./ipc";
import "./styles/quota.css";

export function Bar({ limit: l, spent }: { limit: Limit; spent: boolean }) {
	const now = Date.now();
	const ends = l.resetsAt && l.resetsAt * 1000;
	const over = !!ends && ends <= now;
	const gone = over ? 0 : Math.min(100, Math.max(0, l.used));
	// How much of the period went by: spending faster than this runs out early.
	const pace =
		ends && l.minutes && !over
			? Math.min(
					100,
					Math.max(0, 100 - ((ends - now) / (l.minutes * 60_000)) * 100),
				)
			: null;
	const fast = pace !== null && gone > pace + 1;
	const state = gone >= 99.5 ? "out" : gone >= 90 ? "low" : undefined;
	const value = Math.round(spent ? gone : 100 - gone);
	return (
		<div className="usage-limit" data-state={state}>
			<span>{l.name}</span>
			<strong>
				{value} % {spent ? "usado" : "disponible"}
			</strong>
			<div
				className="usage-track"
				style={
					{
						"--value": `${spent ? gone : 100 - gone}%`,
						"--pace": pace === null ? "" : `${spent ? pace : 100 - pace}%`,
					} as CSSProperties
				}
			>
				<i />
				{pace !== null && <b title={tr("Ritmo parejo hasta la renovación")} />}
			</div>
			<small>
				<span>
					{over
						? tr("Ya renovó")
						: ends
							? trx`Renueva en ${left(ends - now)}`
							: tr("Sin fecha de renovación")}
				</span>
				{state === "out" ? (
					<em>{tr("Agotada")}</em>
				) : state === "low" ? (
					<em>{tr("Por agotarse")}</em>
				) : (
					fast && <em>{tr("Por encima del ritmo")}</em>
				)}
			</small>
		</div>
	);
}
