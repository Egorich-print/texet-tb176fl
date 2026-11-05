<script lang="ts">
	import { api, decodePgm, type RefreshReport } from './api';

	let { path = $bindable(''), format = $bindable('txt') }: { path?: string; format?: string } =
		$props();

	// The panel's real geometry: 600x800 - the panel is portrait. The
	// factory's `set_epd_info` carries 0x320 (800) and 0x258 (600) as the
	// height and the width.
	const WIDTH = 600;
	const HEIGHT = 800;

	let mode = $state<'gray' | 'threshold' | 'dither'>('gray');
	let page = $state(0);
	let intent = $state('fast');
	let showOverlay = $state(true);
	let pgm = $state<string>('');
	let report = $state<RefreshReport | null>(null);
	let busy = $state(false);

	let canvas = $state<HTMLCanvasElement | null>(null);

	/** The reader's text size, as the store holds it. */
	let textSize = $state('NORMAL');
	/** The margin around the text, in pixels. */
	let margin = $state(24);
	/** The leading between the lines, in pixels. */
	let leading = $state(4);
	const TEXT_SIZES = ['SMALL', 'NORMAL', 'LARGE', 'HUGE'];

	/**
	 * Changes the text size.
	 *
	 * The size is stored, not just applied: the reader keeps it between
	 * runs, and every command — the preview, the pagination, the contents —
	 * lays the page out with it, so the whole console shows the same book
	 * at the same size.
	 */
	async function setSize(size: string) {
		textSize = size;
		const state = await api.setReaderSettings(size, margin, leading);
		textSize = state.settings.size;
		margin = state.settings.margin;
		leading = state.settings.leading;
	}

	// Re-render whenever the document, page, mode or intent changes.
	$effect(() => {
		const p = path;
		const f = format;
		const pg = page;
		const it = intent;
		// The settings are part of the layout, so a change to them must
		// re-render the page. The page is laid out by the backend from the
		// *stored* settings, so there is nothing to pass — but the values
		// have to be **read** here, because reading them is what registers
		// the dependency that makes this effect run again.
		void textSize;
		void margin;
		void leading;
		if (!p) return;
		busy = true;
		Promise.all([
			api.renderPagePgm(p, f, pg, WIDTH, HEIGHT),
			api.simulateRefresh(p, f, pg, WIDTH, HEIGHT, it),
		])
			.then(([g, r]) => {
				pgm = g;
				report = r;
			})
			.finally(() => (busy = false));
	});

	// The stored settings, so the console shows the size the reader chose.
	$effect(() => {
		const p = path;
		if (!p) return;
		api.readerState(p).then((state) => {
			textSize = state.settings.size;
			margin = state.settings.margin;
			leading = state.settings.leading;
		});
	});

	// Draw the current page onto the canvas.
	$effect(() => {
		const data = pgm;
		const m = mode;
		const overlay = showOverlay;
		if (!canvas || !data) return;
		const ctx = canvas.getContext('2d');
		if (!ctx) return;
		let img: { width: number; height: number; pixels: Uint8Array };
		try {
			img = decodePgm(data);
		} catch {
			return;
		}
		const imageData = ctx.createImageData(img.width, img.height);
		for (let i = 0; i < img.pixels.length; i++) {
			let v = img.pixels[i];
			if (m === 'threshold') {
				v = v >= 128 ? 255 : 0;
			} else if (m === 'dither') {
				// Ordered 4x4 Bayer threshold on the grayscale value.
				const x = i % img.width;
				const y = (i / img.width) | 0;
				const bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
				const t = bayer[(y % 4) * 4 + (x % 4)] * 16;
				v = v + t >= 255 ? 255 : 0;
			}
			imageData.data[i * 4] = v;
			imageData.data[i * 4 + 1] = v;
			imageData.data[i * 4 + 2] = v;
			imageData.data[i * 4 + 3] = 255;
		}
		ctx.putImageData(imageData, 0, 0);

		if (overlay && report) {
			// Dirty-region overlay: the region the scheduler would drive.
			const m2 = /(\d+)x(\d+)\+(\d+)\+(\d+)/.exec(report.region);
			if (m2) {
				const [, rw, rh, rx, ry] = m2;
				ctx.strokeStyle = 'rgba(220, 60, 60, 0.85)';
				ctx.setLineDash([4, 3]);
				ctx.lineWidth = 1;
				ctx.strokeRect(
					parseInt(rx) + 0.5,
					parseInt(ry) + 0.5,
					parseInt(rw) - 1,
					parseInt(rh) - 1,
				);
				ctx.setLineDash([]);
			}
		}
	});
</script>

<div class="grid">
	<div class="panel">
		<h2>SIMULATED PANEL <span class="dim">600×800 · 4bpp</span></h2>
		<div class="screen">
			<canvas bind:this={canvas} width={WIDTH} height={HEIGHT}></canvas>
			{#if busy}<div class="busy">RENDERING…</div>{/if}
		</div>
	</div>

	<div class="panel side">
		<h2>VIEW MODE</h2>
		<div class="segmented">
			<button class:active={mode === 'gray'} onclick={() => (mode = 'gray')}>GRAYSCALE</button>
			<button class:active={mode === 'threshold'} onclick={() => (mode = 'threshold')}>
				THRESHOLD
			</button>
			<button class:active={mode === 'dither'} onclick={() => (mode = 'dither')}>DITHER</button>
		</div>

		<label class="check">
			<input type="checkbox" bind:checked={showOverlay} />
			DIRTY-REGION OVERLAY
		</label>

		<h2>TEXT SIZE</h2>
		<div class="segmented">
			{#each TEXT_SIZES as size (size)}
				<button class:active={textSize === size} onclick={() => setSize(size)}>
					{size}
				</button>
			{/each}
		</div>

		<h2>PAGE</h2>
		<div class="segmented">
			<button onclick={() => (page = Math.max(0, page - 1))}>◀</button>
			<span class="pageno">{page}</span>
			<button onclick={() => (page = page + 1)}>▶</button>
		</div>

		<h2>REFRESH INTENT</h2>
		<div class="segmented wrap">
			{#each ['fast', 'interactive', 'quality', 'full'] as i (i)}
				<button class:active={intent === i} onclick={() => (intent = i)}>{i.toUpperCase()}</button>
			{/each}
		</div>

		{#if report}
			<h2>SCHEDULER DECISION</h2>
			<dl>
				<dt>mode</dt>
				<dd class="hl">{report.mode}</dd>
				<dt>waveform</dt>
				<dd class="hl">{report.waveform}</dd>
				<dt>region</dt>
				<dd>{report.region}</dd>
				<dt>changed px</dt>
				<dd>{report.changed_pixels.toLocaleString()}</dd>
				<dt>driven px</dt>
				<dd>{report.driven_pixels.toLocaleString()}</dd>
				<dt>est. time</dt>
				<dd>{report.estimated_ms} ms <span class="dim">(model)</span></dd>
				<dt>escalated</dt>
				<dd class:warn={report.escalated_to_full}>{report.escalated_to_full}</dd>
			</dl>
			<p class="note">
				Refresh times come from the scheduler's placeholder policy, not from the panel. Real
				timings are HARDWARE REQUIRED.
			</p>
		{/if}
	</div>
</div>

<style>
	.grid {
		display: grid;
		grid-template-columns: minmax(320px, 1fr) 340px;
		gap: 16px;
		align-items: start;
	}
	.panel {
		border: 1px solid #1d2530;
		background: #0b0f14;
		padding: 12px;
	}
	.panel h2 {
		font-size: 10px;
		letter-spacing: 0.16em;
		color: #6d7c8c;
		margin: 12px 0 6px;
	}
	.panel h2:first-child {
		margin-top: 0;
	}
	.dim {
		color: #44505e;
		letter-spacing: 0.08em;
	}
	.screen {
		position: relative;
		border: 1px solid #2a3644;
		background: #000;
		line-height: 0;
	}
	canvas {
		width: 100%;
		height: auto;
		image-rendering: pixelated;
	}
	.busy {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		background: rgba(7, 9, 12, 0.65);
		color: #37d67a;
		letter-spacing: 0.2em;
		font-size: 11px;
	}
	.segmented {
		display: flex;
		gap: 2px;
	}
	.segmented.wrap {
		flex-wrap: wrap;
	}
	.segmented button {
		flex: 1;
		background: #11161d;
		border: 1px solid #223040;
		color: #7d8c9c;
		padding: 5px 6px;
		font-size: 10px;
		letter-spacing: 0.08em;
	}
	.segmented button.active {
		border-color: #1f6b43;
		color: #37d67a;
		background: #0f1a14;
	}
	.pageno {
		padding: 5px 10px;
		color: #c8d2dc;
		background: #11161d;
		border: 1px solid #223040;
		font-size: 10px;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 10px;
		letter-spacing: 0.1em;
		color: #7d8c9c;
		margin-top: 8px;
	}
	dl {
		display: grid;
		grid-template-columns: 92px 1fr;
		gap: 2px 8px;
		margin: 0;
		font-size: 11px;
	}
	dt {
		color: #5d6b7a;
	}
	dd {
		margin: 0;
		color: #c8d2dc;
	}
	dd.hl {
		color: #37d67a;
	}
	dd.warn {
		color: #e07a6a;
	}
	.note {
		margin: 10px 0 0;
		font-size: 10px;
		color: #4c5a68;
		line-height: 1.5;
	}
</style>
