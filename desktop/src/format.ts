import { locale } from "./i18n";

const whole = new Intl.NumberFormat(locale);
/** «3,24 mil M», «114 M», «452,6 k»: one style for every size, unlike the built-in one. */
export function short(n: number) {
	const [size, unit] =
		n >= 1e9 ? [1e9, " mil M"] : n >= 1e6 ? [1e6, " M"] : [1e3, " k"];
	if (n < 1000) return whole.format(n);
	const v = n / size;
	return (
		v.toLocaleString(locale, {
			maximumFractionDigits: v < 10 ? 2 : v < 1000 ? 1 : 0,
		}) + unit
	);
}
/** «4 d 13 h», «3 h 41 min», «12 min». */
export function left(ms: number) {
	const minutes = Math.max(1, Math.round(ms / 60_000));
	const [d, h, m] = [
		Math.floor(minutes / 1440),
		Math.floor((minutes % 1440) / 60),
		minutes % 60,
	];
	if (d) return h ? `${d} d ${h} h` : `${d} d`;
	return h ? (m ? `${h} h ${m} min` : `${h} h`) : `${m} min`;
}
