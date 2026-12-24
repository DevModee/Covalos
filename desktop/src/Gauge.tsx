import { type CSSProperties, useEffect, useMemo } from "react";
import { type Guide, pressure, skillNames } from "./assist/plan";
import { left, short } from "./format";
import { locale, tr, trx } from "./i18n";
import { Bar } from "./QuotaBar";
import { answered, refreshQuota, tight, useQuotas } from "./quota";
import { openSettings, openThread, useStore } from "./store";

import "./styles/gauge.css";

const money = (micros: number) =>
	`US$\u00a0${(micros / 1e6).toLocaleString(locale, { maximumFractionDigits: 2 })}`;

/** What the conversation holds and what is left to spend, before sending anything. */
export function Gauge({
	provider,
	draft,
	fresh,
	guide,
}: {
	provider: string;
	draft: number;
	fresh: boolean;
	guide: Guide;
}) {
	const messages = useStore((s) => (fresh ? null : s.messages));
	const label = useStore(
		(s) => s.providers.find((p) => p.key === provider)?.label,
	);
	const answer = useQuotas()[provider];
	const quota = answered(answer);
	const task = useMemo(() => {
		const turns = (messages ?? [])
			.filter((m) => m.role === "usage")
			.map((m) => m.body.split("\n").map(Number));
		const current = pressure(messages ?? []);
		const last = turns.at(-1);
		return {
			turns: turns.length,
			cost: turns.reduce((n, t) => n + (t[2] || 0), 0),
			...current,
			sent: last?.[6] ?? 0,
			cached: last?.[7] ?? 0,
		};
	}, [messages]);
	const { held, size } = task;
	const full = size ? Math.min(1, held / size) : 0;
	const state = full >= 0.9 ? "out" : full >= 0.75 ? "low" : undefined;
	const percent = Math.min(100, Math.round(full * 100));
	return (
		<>
			<button
				type="button"
				className="gauge-button"
				popoverTarget="gauge"
				data-state={state}
				aria-label={
					size
						? trx`Contexto ocupado: ${percent} %. Ver cuota`
						: tr("Contexto y cuota")
				}
				title={tr("Contexto y cuota")}
				style={{ "--value": full } as CSSProperties}
			>
				<svg viewBox="0 0 20 20" aria-hidden="true">
					<circle cx="10" cy="10" r="7" />
					<circle cx="10" cy="10" r="7" pathLength="1" />
				</svg>
				{size > 0 && <span>{percent} %</span>}
			</button>
			<div
				className="menu glass gauge"
				id="gauge"
				role="dialog"
				aria-label={tr("Contexto y cuota")}
				popover="auto"
				onToggle={(e) => {
					if (e.newState === "open") void refreshQuota(provider);
				}}
			>
				<section>
					<h4>{tr("Contexto de la conversación")}</h4>
					{size > 0 ? (
						<>
							<div
								className="usage-track"
								data-state={state}
								style={{ "--value": `${percent}%` } as CSSProperties}
							>
								<i />
							</div>
							<p>
								<strong>
									{task.estimated && "≈ "}
									{short(held)}
								</strong>{" "}
								{tr("de")} {short(size)} tokens
								<span>{percent} %</span>
							</p>
							{state && (
								<p className="gauge-hint">
									{tr(
										"Queda poco espacio. Si cambiaste de tema, podés empezar otra tarea.",
									)}
									<button
										type="button"
										className="link"
										popoverTarget="gauge"
										popoverTargetAction="hide"
										onClick={() => void openThread(null)}
									>
										{tr("Empezar otra")}
									</button>
								</p>
							)}
						</>
					) : held > 0 ? (
						<p>
							{task.estimated
								? tr("Contexto estimado")
								: tr("Contexto informado")}{" "}
							<span>
								{task.estimated && "≈ "}
								{short(held)} tokens
							</span>
						</p>
					) : (
						<p>
							{task.turns
								? trx`${label} no informó cuánto ocupa.`
								: fresh
									? tr("El próximo pedido abre otro chat sin este historial.")
									: tr("Se conoce después de la primera respuesta.")}
						</p>
					)}
					{task.sent > 0 && (
						<p>
							{tr("Último envío de texto")}{" "}
							<span>≈ {short(task.sent)} tokens</span>
						</p>
					)}
					{task.cached > 0 && (
						<p>
							{tr("Entrada desde caché")}{" "}
							<span>{short(task.cached)} tokens</span>
						</p>
					)}
					{draft > 0 && (
						<p>
							{tr("Tu mensaje")}{" "}
							<span>≈ {short(Math.ceil(draft / 3))} tokens</span>
						</p>
					)}
					{draft > 0 && guide.skills.length > 0 && (
						<p>
							{tr("Guías para este pedido")}{" "}
							<span>{guide.skills.map((k) => skillNames[k]).join(" · ")}</span>
						</p>
					)}
					{guide.inputLimit > 0 && (
						<p>
							{tr("Tope de texto")}{" "}
							<span>≈ {short(guide.inputLimit)} tokens</span>
						</p>
					)}
					{guide.turnMinutes > 0 && (
						<p>
							{tr("Tiempo máximo")} <span>{guide.turnMinutes} min</span>
						</p>
					)}
					{task.cost > 0 && (
						<p>
							{tr("Esta tarea,")} {task.turns}{" "}
							{task.turns === 1 ? "turno" : "turnos"}
							<span
								title={tr("Lo que costaría por API. Tu plan no se cobra así.")}
							>
								{tr("equivale a")} {money(task.cost)}
							</span>
						</p>
					)}
				</section>
				<section>
					<h4>
						{tr("Cuota de")} {label}
					</h4>
					{quota ? (
						quota.limits.map((l) => (
							<Bar key={l.name} limit={l} spent={false} />
						))
					) : (
						<p>
							{!answer
								? tr("Consultando…")
								: answer === "silent"
									? tr("Este programa no informa su cuota.")
									: "error" in answer && answer.error}
						</p>
					)}
				</section>
				<button
					type="button"
					className="gauge-more"
					popoverTarget="gauge"
					popoverTargetAction="hide"
					onClick={() => openSettings("usage")}
				>
					{tr("Ver uso y límites")}
				</button>
			</div>
		</>
	);
}

/** Appears only when little is left, and before the message is sent. */
export function LowQuota({
	provider,
	writing,
}: {
	provider: string;
	writing: boolean;
}) {
	useEffect(() => {
		if (writing) void refreshQuota(provider, 300_000);
	}, [provider, writing]);
	const limit = tight(useQuotas()[provider]);
	if (!limit || !writing) return null;
	const rest = Math.max(0, Math.round(100 - limit.used));
	return (
		<p className="low-quota" role="status">
			{rest ? trx`Queda ${rest} % de tu cuota` : tr("Se agotó tu cuota")} ·{" "}
			{limit.name.toLowerCase()}
			{limit.resetsAt &&
				trx` · renueva en ${left(limit.resetsAt * 1000 - Date.now())}`}
		</p>
	);
}
