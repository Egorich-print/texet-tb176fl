/** Decodes a bounded, complete base64-encoded 8-bit binary PGM. */
export function decodePgm(base64: string): { width: number; height: number; pixels: Uint8Array } {
	const bin = atob(base64);
	let idx = 0;
	const asciiSpace = (c: string) => c === ' ' || c === '\t' || c === '\r' || c === '\n';
	const skipHeaderSpace = () => {
		while (idx < bin.length) {
			if (asciiSpace(bin[idx])) {
				idx++;
			} else if (bin[idx] === '#') {
				while (idx < bin.length && bin[idx] !== '\n') idx++;
			} else {
				break;
			}
		}
	};
	const readToken = () => {
		skipHeaderSpace();
		const start = idx;
		while (idx < bin.length && !asciiSpace(bin[idx])) idx++;
		if (start === idx) throw new Error('truncated PGM header');
		return bin.slice(start, idx);
	};
	if (readToken() !== 'P5') throw new Error('not a binary PGM');
	const numberToken = (name: string, maximum: number) => {
		const token = readToken();
		if (!/^[0-9]+$/.test(token)) throw new Error(`invalid PGM ${name}`);
		const value = Number(token);
		if (!Number.isSafeInteger(value) || value < 1 || value > maximum) {
			throw new Error(`PGM ${name} is out of range`);
		}
		return value;
	};
	const width = numberToken('width', 600);
	const height = numberToken('height', 800);
	if (numberToken('maximum value', 255) !== 255) {
		throw new Error('only 8-bit PGM frames are supported');
	}
	// The separator belongs to the header; accepting a missing one would let
	// the first pixel be consumed as part of the maximum-value token.
	if (idx >= bin.length || !asciiSpace(bin[idx])) throw new Error('truncated PGM header');
	if (bin[idx] === '\r' && bin[idx + 1] === '\n') idx++;
	idx++;
	const length = width * height;
	if (bin.length - idx !== length) {
		throw new Error(`PGM payload length mismatch: expected ${length}, got ${bin.length - idx}`);
	}
	const pixels = new Uint8Array(length);
	for (let i = 0; i < length; i++) pixels[i] = bin.charCodeAt(idx + i);
	return { width, height, pixels };
}
