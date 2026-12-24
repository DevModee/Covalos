/** An address of this computer, or nothing. Other sites open in the person's browser. */
export function localUrl(typed: string) {
	const raw = typed.trim();
	if (!raw) return null;
	try {
		const url = new URL(
			/^\d{2,5}(\/|$)/.test(raw)
				? `http://localhost:${raw}`
				: /^[a-z]+:\/\//i.test(raw)
					? raw
					: `http://${raw}`,
		);
		if (["0.0.0.0", "[::1]"].includes(url.hostname)) url.hostname = "localhost";
		if (url.protocol !== "http:") return null;
		return ["localhost", "127.0.0.1"].includes(url.hostname) ? url.href : null;
	} catch {
		return null;
	}
}
/** The last address a server printed in the terminal. */
export function printedUrl(output: string) {
	const all = output.match(
		/http:\/\/(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\]):\d{2,5}[^\s"'`)\]]*/g,
	);
	return all ? localUrl(all[all.length - 1]) : null;
}
