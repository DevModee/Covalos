import { BODY } from "./Luma";
import type { Mode } from "./store";

/** One figure for both: with eyes Luma works, with the signs of code as eyes the person does. */
export const ModeMark = ({ mode }: { mode: Mode }) => (
	<svg
		className="mode-mark"
		data-of={mode}
		viewBox="19 13 162 134"
		aria-hidden="true"
	>
		<path d={BODY} />
		{mode === "ade" ? (
			<g className="mode-eyes">
				<rect x="69" y="62" width="17" height="38" rx="8.5" />
				<rect x="114" y="62" width="17" height="38" rx="8.5" />
			</g>
		) : (
			<g className="mode-code">
				<path d="M84 59L63 80L84 101" />
				<path d="M116 59L137 80L116 101" />
			</g>
		)}
	</svg>
);
