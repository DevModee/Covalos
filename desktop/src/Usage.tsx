import { RefreshCw } from "lucide-react";
import { type CSSProperties, useEffect, useMemo, useState } from "react";
import { short } from "./format";
import { locale, tr, trx } from "./i18n";
import { ipc, type UsageRow } from "./ipc";
import { Brand } from "./Models";
import { Bar } from "./QuotaBar";
import { type Answer, answered, asked, refreshQuota, useQuotas } from "./quota";
import { Spending } from "./Spending";
import "./styles/usage.css";

const names: Record<string, string> = {
	"claude-code": "Claude Code",
	codex: "OpenAI Codex",
	antigravity: "Antigravity",
	opencode: "OpenCode",
	devin: "Devin",
};
const ranges = [
	[7, tr("7 días")],
	[30, tr("30 días")],
	[90, tr("90 días")],
	[0, tr("Todo")],
] as const;
const kinds = [
	["read", tr("Caché leída")],
	["write", tr("Caché escrita")],
	["input", tr("Entrada")],
	["output", tr("Salida")],
] as const;
const DAY = 86_400_000;

const whole = new Intl.NumberFormat(locale);
const percent = new Intl.NumberFormat(locale, {
	style: "percent",
	maximumFractionDigits: 1,
});
/** What was used is never shown as nothing. */
const share = (part: number) =>
	part > 0 && part < 0.001
		? `< ${percent.format(0.001)}`
		: percent.format(part);
const day = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" });
const month = new Intl.DateTimeFormat(locale, { month: "short" });
const clock = new Intl.DateTimeFormat(locale, {
	hour: "2-digit",
	minute: "2-digit",
});

const midnight = (at: number) => new Date(at).setHours(0, 0, 0, 0);
/** By calendar, not by hours: a day can last 23 or 25. */
const shift = (at: number, days: number) => {
	const d = new Date(at);
	return d.setDate(d.getDate() + days);
};
const between = (a: number, b: number) => Math.round((b - a) / DAY);
const total = (r: UsageRow) => r.input + r.read + r.write + r.output;
const sum = (rows: UsageRow[], of = total) =>
	rows.reduce((n, r) => n + of(r), 0);

/** `claude-opus-5-6-20260101` reads as «Claude Opus 5.6». */
export function modelName(id: string) {
	const clean = id
		.replace(/^.*\//, "")
		.replace(/-20\d{6}$/, "")
		.replace(/(\d)-(?=\d+(\D|$))/g, "$1.");
	return clean
		.split("-")
		.map((w) =>
			/^(gpt|glm|swe)$/i.test(w)
				? w.toUpperCase()
				: w.charAt(0).toUpperCase() + w.slice(1),
		)
		.join(" ")
		.replace(/^(GPT|GLM|SWE) (?=\d)/, "$1-");
}
/** Kept while the window is open, so coming back shows the last numbers at once. */
let known: { rows: UsageRow[] | null; at: number } = { rows: null, at: 0 };

export function Usage() {
	const [data, setData] = useState(known);
	const quotas = useQuotas();
	const [busy, setBusy] = useState({ rows: false, quotas: false });
	const [error, setError] = useState("");
	const [spent, setSpent] = useState(false);
	const [range, setRange] = useState(30);
	const [turn, again] = useState(0);
	useEffect(() => {
		let here = true;
		const put = (part: Partial<typeof known>) => {
			known = { ...known, ...part };
			if (here) setData(known);
		};
		const age = turn ? 0 : 60_000;
		void Promise.all(asked.map((p) => refreshQuota(p, age))).then(
			() => here && setBusy((b) => ({ ...b, quotas: false })),
		);
		const old = Date.now() - known.at >= age;
		setBusy({ rows: old, quotas: true });
		setError("");
		if (old)
			void (async () => {
				try {
					if (!known.rows) {
						const rows = await ipc.tokens(false);
						if (rows.length) put({ rows });
					}
					put({ rows: await ipc.tokens(true), at: Date.now() });
				} catch (e) {
					if (here) setError(String(e));
				}
				if (here) setBusy((b) => ({ ...b, rows: false }));
			})();
		return () => {
			here = false;
		};
	}, [turn]);
	const working = busy.rows || busy.quotas;
	const used = new Set(data.rows?.map((r) => r.provider));
	return (
		<div className="usage-page">
			<section>
				<div className="usage-head">
					<h3>{tr("Cuota")}</h3>
					<small role="status">
						{working
							? tr("Actualizando…")
							: data.at
								? trx`Actualizado a las ${clock.format(data.at)}`
								: ""}
					</small>
					<fieldset
						className="segmented"
						aria-label={tr("Qué mostrar de la cuota")}
					>
						<button
							type="button"
							aria-pressed={!spent}
							onClick={() => setSpent(false)}
						>
							{tr("Disponible")}
						</button>
						<button
							type="button"
							aria-pressed={spent}
							onClick={() => setSpent(true)}
						>
							{tr("Usado")}
						</button>
					</fieldset>
					<button
						type="button"
						className="icon"
						aria-label={tr("Actualizar el uso")}
						title={tr("Actualizar")}
						aria-busy={working}
						disabled={working}
						onClick={() => again((n) => n + 1)}
					>
						<RefreshCw />
					</button>
				</div>
				<ul className="usage-card">
					{Object.keys(names)
						.filter((p) => asked.includes(p) || used.has(p))
						.map((p) => (
							<Provider
								key={p}
								provider={p}
								answer={asked.includes(p) ? quotas[p] : "silent"}
								spent={spent}
							/>
						))}
				</ul>
			</section>
			{error && (
				<p className="usage-error" role="alert">
					{tr("No pude leer los registros:")} {error}
				</p>
			)}
			{data.rows ? (
				<Tokens rows={data.rows} range={range} onRange={setRange} />
			) : (
				!error && (
					<section className="usage-first">
						<h3>Tokens</h3>
						<p>
							{tr(
								"Leyendo los registros de esta computadora. La primera vez recorre todo tu historial; después solo lo nuevo.",
							)}
						</p>
					</section>
				)
			)}
			<Spending range={range} turn={turn} />
			<p className="settings-note">
				{tr(
					"Los tokens salen de los contadores que cada programa guarda en esta computadora, lo hayas usado desde Covalos o no. La cuota la informa el propio programa. Covalos no lee tus credenciales ni envía estos datos.",
				)}
			</p>
		</div>
	);
}

function Mark({ provider }: { provider: string }) {
	const own = provider !== "opencode" && provider !== "devin";
	return (
		<span className="setting-mark" aria-hidden="true">
			{own ? <Brand provider={provider} /> : names[provider].charAt(0)}
		</span>
	);
}
function Provider({
	provider,
	answer,
	spent,
}: {
	provider: string;
	answer?: Answer;
	spent: boolean;
}) {
	const quota = answered(answer);
	return (
		<li className="usage-provider">
			<Mark provider={provider} />
			<div className="usage-who">
				<strong>{names[provider]}</strong>
				{quota?.plan && (
					<small>
						Plan {quota.plan.charAt(0).toUpperCase() + quota.plan.slice(1)}
					</small>
				)}
				{!!quota?.resets && (
					<small>
						{quota.resets === 1
							? tr("1 reinicio de regalo")
							: trx`${quota.resets} reinicios de regalo`}
					</small>
				)}
			</div>
			<div className="usage-limits">
				{quota ? (
					quota.limits.map((l) => <Bar key={l.name} limit={l} spent={spent} />)
				) : (
					<small className="usage-silent">
						{!answer
							? tr("Consultando…")
							: answer === "silent"
								? asked.includes(provider)
									? tr("No está instalado en esta computadora.")
									: tr("Este programa no informa su cuota.")
								: "error" in answer && answer.error}
					</small>
				)}
			</div>
		</li>
	);
}
function Tokens({
	rows,
	range,
	onRange,
}: {
	rows: UsageRow[];
	range: number;
	onRange: (days: number) => void;
}) {
	const [all, showAll] = useState(false);
	const today = midnight(Date.now());
	const byDay = useMemo(() => {
		const days = new Map<number, number>();
		for (const r of rows) {
			const d = midnight(r.at * 1000);
			days.set(d, (days.get(d) ?? 0) + total(r));
		}
		return days;
	}, [rows]);
	if (!rows.length)
		return (
			<section className="usage-first">
				<h3>Tokens</h3>
				<p>
					{tr("Todavía no hay registros de ningún agente en esta computadora.")}
				</p>
			</section>
		);
	const first = midnight(rows[0].at * 1000);
	const from = range ? shift(today, 1 - range) : first;
	const shown = rows.filter((r) => r.at * 1000 >= from);
	const count = sum(shown);
	const length = between(from, today) + 1;
	const days = Array.from({ length }, (_, i) => {
		const at = shift(from, i);
		return { at, tokens: byDay.get(at) ?? 0 };
	});
	const active = days.filter((d) => d.tokens);
	const top = active.reduce((a, b) => (b.tokens > a.tokens ? b : a), days[0]);
	let run = 0;
	let streak = 0;
	for (const d of days) {
		run = d.tokens ? run + 1 : 0;
		streak = Math.max(streak, run);
	}
	const group = (of: (r: UsageRow) => string) => {
		const found = new Map<string, UsageRow[]>();
		for (const r of shown) {
			const k = of(r);
			const list = found.get(k);
			if (list) list.push(r);
			else found.set(k, [r]);
		}
		return [...found.values()]
			.map((list) => ({
				provider: list[0].provider,
				model: list[0].model,
				tokens: sum(list),
				calls: sum(list, (r) => r.calls),
			}))
			.sort((a, b) => b.tokens - a.tokens);
	};
	const providers = group((r) => r.provider);
	const models = group((r) => `${r.provider}\n${r.model}`);
	return (
		<>
			<section>
				<div className="usage-head">
					<h3>Tokens</h3>
					<fieldset className="segmented" aria-label={tr("Período")}>
						{ranges.map(([n, label]) => (
							<button
								type="button"
								key={n}
								aria-pressed={range === n}
								onClick={() => onRange(n)}
							>
								{label}
							</button>
						))}
					</fieldset>
				</div>
				<div className="usage-card usage-tokens">
					<div className="usage-hero">
						<strong title={whole.format(count)}>{short(count)}</strong>
						<small>
							{range
								? trx`tokens en los últimos ${range} días`
								: trx`tokens desde el ${day.format(first)} de ${new Date(first).getFullYear()}`}
						</small>
					</div>
					<Columns days={days} />
					<dl className="usage-stats">
						<Stat name={tr("Promedio por día activo")}>
							{short(count / Math.max(1, active.length))}
						</Stat>
						<Stat name={tr("Día de mayor uso")}>
							{short(top.tokens)}
							{top.tokens > 0 && <small>{day.format(top.at)}</small>}
						</Stat>
						<Stat name={tr("Días activos")}>
							{active.length}
							<small>
								{tr("de")} {length}
							</small>
						</Stat>
						<Stat name={tr("Racha más larga")}>
							{streak} <small>{streak === 1 ? tr("día") : tr("días")}</small>
						</Stat>
					</dl>
					<div className="usage-parts" aria-hidden="true">
						{kinds.map(([k]) => {
							const n = sum(shown, (r) => r[k]);
							return (
								n > 0 && <i key={k} data-kind={k} style={{ flexGrow: n }} />
							);
						})}
					</div>
					<ul className="usage-legend">
						{kinds.map(([k, label]) => {
							const n = sum(shown, (r) => r[k]);
							return (
								<li key={k}>
									<i data-kind={k} />
									<span>{label}</span>
									<strong>{short(n)}</strong>
									<small>{share(count ? n / count : 0)}</small>
								</li>
							);
						})}
					</ul>
				</div>
			</section>
			<section>
				<h3>{tr("Por proveedor")}</h3>
				<ul className="usage-card usage-ranking">
					{providers.map((p) => (
						<li key={p.provider}>
							<Mark provider={p.provider} />
							<span>{names[p.provider] ?? p.provider}</span>
							<i
								style={
									{
										"--value": `${(p.tokens / providers[0].tokens) * 100}%`,
									} as CSSProperties
								}
							/>
							<strong>{short(p.tokens)}</strong>
							<small>{share(p.tokens / count)}</small>
						</li>
					))}
				</ul>
			</section>
			<section>
				<h3>{tr("Por modelo")}</h3>
				<div className="usage-card usage-table">
					<table>
						<thead>
							<tr>
								<th scope="col">{tr("Modelo")}</th>
								<th scope="col">{tr("Respuestas")}</th>
								<th scope="col">Tokens</th>
								<th scope="col">{tr("Parte")}</th>
							</tr>
						</thead>
						<tbody>
							{(all ? models : models.slice(0, 8)).map((m) => (
								<tr key={`${m.provider} ${m.model}`}>
									<th scope="row" title={m.model}>
										{modelName(m.model)}
										<small>{names[m.provider] ?? m.provider}</small>
									</th>
									<td>{whole.format(m.calls)}</td>
									<td>{short(m.tokens)}</td>
									<td>{share(m.tokens / count)}</td>
								</tr>
							))}
						</tbody>
					</table>
					{models.length > 8 && (
						<button type="button" onClick={() => showAll(!all)}>
							{all ? tr("Ver menos") : trx`Ver los ${models.length} modelos`}
						</button>
					)}
				</div>
			</section>
			<Year byDay={byDay} today={today} />
		</>
	);
}
function Stat({ name, children }: { name: string; children: React.ReactNode }) {
	return (
		<div>
			<dt>{name}</dt>
			<dd>{children}</dd>
		</div>
	);
}

type Day = { at: number; tokens: number };
/** One column per day, or per week and month when there would be too many to see. */
function Columns({ days }: { days: Day[] }) {
	const [at, point] = useState<number | null>(null);
	const step = days.length > 365 ? "month" : days.length > 92 ? "week" : "day";
	const bins: (Day & { to: number })[] = [];
	for (const d of days) {
		const last = bins.at(-1);
		const date = new Date(d.at);
		const fresh =
			step === "day" ||
			(step === "week" ? date.getDay() === 1 : date.getDate() === 1);
		if (last && !fresh) {
			last.tokens += d.tokens;
			last.to = d.at;
		} else bins.push({ ...d, to: d.at });
	}
	const peak = Math.max(1, ...bins.map((b) => b.tokens));
	// Rounded up to a number that is easy to read.
	const unit = 10 ** Math.floor(Math.log10(peak));
	const roof = ([1, 2, 5, 10].find((n) => n * unit >= peak) ?? 10) * unit;
	const labels = new Set(
		[0, 0.25, 0.5, 0.75, 1].map((f) => Math.round(f * (bins.length - 1))),
	);
	const tip = at === null ? null : bins[at];
	const name = (b: (typeof bins)[number]) =>
		b.at === b.to
			? day.format(b.at)
			: `${day.format(b.at)} – ${day.format(b.to)}`;
	return (
		<figure className="usage-chart">
			<figcaption>
				{tr("Tokens por")}{" "}
				{step === "day" ? tr("día") : step === "week" ? "semana" : "mes"}
			</figcaption>
			<div className="usage-plot">
				<span style={{ top: 0 }}>{short(roof)}</span>
				<span style={{ top: "50%" }}>{short(roof / 2)}</span>
				<span style={{ top: "100%" }}>0</span>
				<div
					className="usage-columns"
					role="img"
					aria-label={trx`Máximo ${short(peak)}: ${bins
						.filter((b) => b.tokens === peak)
						.map(name)
						.join(", ")}`}
					onPointerLeave={() => point(null)}
					onPointerMove={(e) => {
						const r = e.currentTarget.getBoundingClientRect();
						const i = Math.floor(
							((e.clientX - r.left) / r.width) * bins.length,
						);
						point(Math.min(bins.length - 1, Math.max(0, i)));
					}}
				>
					{bins.map((b, i) => (
						<i
							key={b.at}
							data-on={at === i || undefined}
							style={{ "--value": b.tokens / roof } as CSSProperties}
						/>
					))}
				</div>
				{tip && at !== null && (
					<div
						className="usage-tip"
						style={{ left: `${((at + 0.5) / bins.length) * 100}%` }}
					>
						<strong>{short(tip.tokens)}</strong>
						<small>{name(tip)}</small>
					</div>
				)}
			</div>
			<div className="usage-axis" aria-hidden="true">
				{[...labels].map((i) => (
					<span key={i} style={{ left: `${((i + 0.5) / bins.length) * 100}%` }}>
						{day.format(bins[i].at)}
					</span>
				))}
			</div>
		</figure>
	);
}

/** Twelve months, a column per week starting on Monday. */
function Year({ byDay, today }: { byDay: Map<number, number>; today: number }) {
	const [tip, point] = useState<Day | null>(null);
	const start = shift(today, -364 - ((new Date(today).getDay() + 6) % 7));
	const cells = Array.from({ length: between(start, today) + 1 }, (_, i) => {
		const at = shift(start, i);
		return { at, tokens: byDay.get(at) ?? 0 };
	});
	const sorted = cells
		.map((c) => c.tokens)
		.filter(Boolean)
		.sort((a, b) => a - b);
	const quarter = [0.25, 0.5, 0.75].map(
		(f) => sorted[Math.floor(sorted.length * f)] ?? 0,
	);
	const level = (n: number) =>
		n ? 1 + quarter.filter((q) => n >= q).length : 0;
	const weeks = Math.ceil(cells.length / 7);
	const months: [number, string][] = [];
	for (let w = 0; w < weeks; w++) {
		const at = cells[w * 7].at;
		if (new Date(at).getDate() <= 7 && w < weeks - 1)
			months.push([w, month.format(at)]);
	}
	return (
		<section>
			<div className="usage-head">
				<h3>{tr("Últimos 12 meses")}</h3>
				<small>
					{tip
						? `${day.format(tip.at)} · ${tip.tokens ? short(tip.tokens) : tr("sin uso")}`
						: trx`${sorted.length} días con uso`}
				</small>
			</div>
			<div className="usage-card usage-year">
				<div
					className="usage-months"
					aria-hidden="true"
					style={{ "--weeks": weeks } as CSSProperties}
				>
					{months.map(([w, name]) => (
						<span key={w} style={{ gridColumn: `${w + 1} / span 4` }}>
							{name}
						</span>
					))}
				</div>
				<div
					className="usage-days"
					role="img"
					aria-label={trx`${sorted.length} días con uso en los últimos 12 meses`}
					style={{ "--weeks": weeks } as CSSProperties}
					onPointerLeave={() => point(null)}
					onPointerOver={(e) => {
						const i = (e.target as HTMLElement).dataset.i;
						point(i === undefined ? null : cells[Number(i)]);
					}}
				>
					{cells.map((c, i) => (
						<i key={c.at} data-i={i} data-level={level(c.tokens)} />
					))}
				</div>
				<div className="usage-scale" aria-hidden="true">
					{tr("Menos")}
					{[0, 1, 2, 3, 4].map((n) => (
						<i key={n} data-level={n} />
					))}
					{tr("Más")}
				</div>
			</div>
		</section>
	);
}
