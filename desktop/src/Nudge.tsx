import { X } from "lucide-react";
import { tr } from "./i18n";
import { type Finding, putAside, useSettled } from "./presence";

/** What Luma noticed, beside her. One thing at a time, and it can be put aside. */
export function Nudge({ finding }: { finding: Finding | null }) {
	const settled = useSettled(finding?.id);
	if (!finding || !settled) return null;
	return (
		<div className="nudge" role="status" data-kind={finding.kind}>
			<span title={finding.text}>{finding.text}</span>
			<button type="button" className="button" onClick={finding.run}>
				{finding.action}
			</button>
			<button
				type="button"
				className="icon"
				aria-label={tr("Dejarlo de lado")}
				title={tr("Dejarlo de lado")}
				onClick={() => putAside(finding)}
			>
				<X />
			</button>
		</div>
	);
}
