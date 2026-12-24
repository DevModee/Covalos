import {
	BookMinus,
	Columns2,
	ListChecks,
	PanelsTopLeft,
	Inbox as Tray,
	X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { tr } from "../i18n";
import { useStore } from "../store";
import { Arena } from "./Arena";
import { type Capabilities, workspace } from "./api";
import { Graveyard } from "./Graveyard";
import { Inbox } from "./Inbox";
import { enabled } from "./plans";
import { Verification } from "./Verification";
import "./workspace.css";

const sections = [
	["inbox", tr("Bandeja"), Tray],
	["graveyard", tr("Decisiones"), BookMinus],
	["verification", tr("Verificación"), ListChecks],
	["arena", tr("Arena local"), Columns2],
] as const;
type Section = (typeof sections)[number][0];

export function WorkspaceTools() {
	const view = useStore((s) => s.view);
	if (!view) return null;
	return (
		<Tools key={view.epoch} epoch={view.epoch} project={view.workspace.name} />
	);
}

function Tools({ epoch, project }: { epoch: number; project: string }) {
	const api = useMemo(() => workspace(epoch), [epoch]);
	const dialog = useRef<HTMLDialogElement>(null);
	const [open, toggle] = useState(false);
	const [caps, setCaps] = useState<Capabilities>();
	const [section, choose] = useState<Section>();
	const [error, fail] = useState("");
	const [listening, listen] = useState(false);
	useEffect(() => {
		if (!open) return;
		let current = true;
		fail("");
		api.catalog().then(
			(next) => {
				if (!current) return;
				setCaps(next);
				choose((last) =>
					last && (last === "verification" || enabled(next.catalog, last))
						? last
						: enabled(next.catalog, "inbox")
							? "inbox"
							: "verification",
				);
				if (!enabled(next.catalog, "shadow")) listen(false);
			},
			(e) => {
				if (current && api.current()) fail(String(e));
			},
		);
		return () => {
			current = false;
		};
	}, [api, open]);
	const close = () => {
		dialog.current?.close();
		toggle(false);
	};
	const label = tr("Herramientas del proyecto");
	const hasShadow = !!caps && enabled(caps.catalog, "shadow");
	const multiple = !!caps && enabled(caps.catalog, "inbox");
	return (
		<>
			<button
				type="button"
				className="icon ws-trigger"
				aria-label={label}
				aria-haspopup="dialog"
				aria-expanded={open}
				title={
					listening ? tr("Herramientas del proyecto · Shadow activo") : label
				}
				data-listening={listening}
				onClick={() => {
					toggle(true);
					dialog.current?.showModal();
				}}
			>
				<PanelsTopLeft />
			</button>
			{createPortal(
				<dialog
					className="ws-dialog"
					data-compact={!multiple}
					aria-label={label}
					ref={dialog}
					onCancel={(e) => {
						e.preventDefault();
						close();
					}}
				>
					<div className="ws-top">
						<PanelsTopLeft aria-hidden="true" />
						<strong>{label}</strong>
						<small className="clip">{project}</small>
						<button
							type="button"
							className="icon"
							aria-label={tr("Cerrar herramientas")}
							onClick={close}
						>
							<X />
						</button>
					</div>
					{error ? (
						<p className="ws-error" role="alert">
							{error}
						</p>
					) : !caps || !section ? (
						<p role="status">{tr("Leyendo el proyecto…")}</p>
					) : (
						<>
							{multiple && (
								<fieldset
									className="ws-sections"
									aria-label={tr("Herramientas")}
								>
									{sections.map(
										([id, text, Icon]) =>
											(id === "verification" || enabled(caps.catalog, id)) && (
												<button
													type="button"
													key={id}
													aria-pressed={section === id}
													onClick={() => choose(id)}
												>
													<Icon aria-hidden="true" />
													{text}
													{id === "verification" && listening && (
														<span className="ws-on">{tr("Activo")}</span>
													)}
												</button>
											),
									)}
								</fieldset>
							)}
							<div className="ws-body">
								{section === "inbox" && <Inbox api={api} />}
								{section === "graveyard" && <Graveyard api={api} />}
								<div hidden={section !== "verification"}>
									<Verification
										api={api}
										automatic={hasShadow}
										enabled={listening}
										onToggle={listen}
									/>
								</div>
								{enabled(caps.catalog, "arena") && (
									<div hidden={section !== "arena"}>
										<Arena api={api} available={caps.providers} />
									</div>
								)}
							</div>
						</>
					)}
				</dialog>,
				document.body,
			)}
		</>
	);
}
