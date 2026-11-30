<script lang="ts">
	import {
		api,
		decodePgm,
		type ExportedFrames,
		type QueueStep,
		type RefreshReport,
	} from './api';

	let { path = $bindable(''), format = $bindable('txt') }: { path?: string; format?: string } =
		$props();

	// The panel's real geometry: 600x800 - the panel is portrait. The
	// factory's `set_epd_info` carries 0x320 (800) and 0x258 (600) as the
	// height and the width.
	const WIDTH = 600;
	const HEIGHT = 800;

	let mode = $state<'gray' | 'threshold' | 'dither'>('gray');
	// Which picture the canvas shows: the **glass** (what the panel really
	// shows, the ghost included) or the **target** (what the page asked
	// for). The difference between the two is the ghost.
	let view = $state<'glass' | 'target'>('glass');
	let page = $state(0);
	let intent = $state('fast');
	let showOverlay = $state(true);
	let pgm = $state<string>('');
	let glassPgm = $state<string>('');
	let report = $state<RefreshReport | null>(null);
	let busy = $state(false);
	let error = $state('');
	let pageCount = $state(0);

	// The refresh queue: refreshes to run, in order, against the same glass.
	let queue = $state<QueueStep[]>([]);
	// The timed refresh: an idle refresh, every N seconds.
	let timed = $state(false);
	let timedSeconds = $state(5);
	let exported = $state<ExportedFrames | null>(null);

	let canvas = $state<HTMLCanvasElement | null>(null);

	/** The reader's text size, as the store holds it. */
	let textSize = $state('NORMAL');
	/** The margin around the text, in pixels. */
	let margin = $state(24);
	/** The leading between the lines, in pixels. */
	let leading = $state(4);
	const TEXT_SIZES = ['SMALL', 'NORMAL', 'LARGE', 'HUGE'];

	// A run counter: only the newest refresh may write its result, so a
	// slow one cannot overwrite a newer picture.
	let seq = 0;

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

	/**
	 * Drives one refresh against the session's glass and reads it back.
	 *
	 * The glass is the session's **own** panel: it keeps what the last
	 * refresh left behind, ghost included, so the picture below is what the
	 * device's glass would show — not a fresh render of the page.
	 */
	async function refreshNow(p: string, f: string, pg: number, it: string) {
		if (!p) return;
		const mine = ++seq;
		busy = true;
		error = '';
		try {
			const [pagePgm, refresh] = await Promise.all([
				api.renderPagePgm(p, f, pg, WIDTH, HEIGHT),
				api.simulateRefresh(p, f, pg, WIDTH, HEIGHT, it),
			]);
			// The glass is read **after** the refresh, so it is the state the
			// refresh left and not the one before it.
			const glass = await api.panelPgm();
			if (mine !== seq) return;
			pgm = pagePgm;
			report = refresh;
			glassPgm = glass;
		} catch (cause) {
			if (mine === seq) error = `Refresh failed: ${String(cause)}`;
		} finally {
			if (mine === seq) busy = false;
		}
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
		void refreshNow(p, f, pg, it);
	});

	// The stored settings and the page bound come from the same backend as the
	// picture. A fast document switch must not let an older response win.
	$effect(() => {
		const p = path;
		const f = format;
		if (!p) return;
		const mine = seq;
		Promise.all([api.readerState(p), api.paginate(p, f, WIDTH, HEIGHT)])
			.then(([state, pages]) => {
				if (mine !== seq) return;
				textSize = state.settings.size;
				margin = state.settings.margin;
				leading = state.settings.leading;
				pageCount = pages.length;
				page = Math.min(page, Math.max(0, pageCount - 1));
			})
			.catch((cause) => {
				if (mine === seq) error = `Document load failed: ${String(cause)}`;
			});
	});

	// The **timed refresh**: an idle refresh every N seconds, against the
	// same glass. The timer is cleared when it is switched off, when the
	// interval changes, or when the document changes.
	$effect(() => {
		const on = timed;
		const secs = timedSeconds;
		const p = path;
		if (!on || !p) return;
		const id = setInterval(() => {
			void refreshNow(p, format, page, intent);
		}, Math.max(1, secs) * 1000);
		return () => clearInterval(id);
	});

	/** Adds the current intent to the refresh queue. */
	async function queueStep() {
		queue = await api.queueRefresh(intent, `${intent} — page ${page + 1}`);
	}

	/**
	 * Runs the queue: every step, in order, against the same glass.
	 *
	 * The steps are refreshes that **ran**, so the queue empties and the
	 * glass keeps everything they left behind.
	 */
	async function runQueue() {
		const reports = await api.runRefreshQueue(path, format, page, WIDTH, HEIGHT);
		queue = [];
		if (reports.length > 0) report = reports[reports.length - 1];
		glassPgm = await api.panelPgm();
	}

	/** Empties the queue without running it. */
	async function clearQueue() {
		queue = await api.clearRefreshQueue();
	}

	/** Wipes the glass: the next refresh starts from a blank panel. */
	async function resetGlass() {
		await api.resetPanel();
		await refreshNow(path, format, page, intent);
	}

	/** Writes the glass and the target out as test frames. */
	async function exportFrames() {
		exported = await api.exportFrames(path, format, page, WIDTH, HEIGHT);
	}

	// Draw the current picture onto the canvas.
	$effect(() => {
		const data = view === 'glass' ? glassPgm : pgm;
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

	/** A byte count as MiB — the refresh's cost in memory on the device. */
	function mib(bytes: number): string {
		return `${(bytes / 1048576).toFixed(2)} MiB`;
	}
</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
<div class="grid">
	<div class="panel">
		<h2>
			{#if view === 'glass'}
				THE GLASS <span class="dim">what the panel shows — the ghost included</span>
			{:else}
				THE TARGET <span class="dim">what the page asked for</span>
			{/if}
		</h2>
		<div class="segmented">
			<button class:active={view === 'glass'} onclick={() => (view = 'glass')}>GLASS</button>
			<button class:active={view === 'target'} onclick={() => (view = 'target')}>TARGET</button>
		</div>
		<div class="screen">
			<canvas bind:this={canvas} width={WIDTH} height={HEIGHT}></canvas>
			{#if busy}<div class="busy">RENDERING…</div>{/if}
		</div>
		<p class="note">
			The glass is the session's own panel: it keeps what the last refresh left behind, so
			turning a page twice shows the ghost the first turn left. The target is what the page
			asked for — the difference between the two pictures is the ghost.
		</p>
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
			<button aria-label="Previous page" disabled={busy || page === 0} onclick={() => (page = Math.max(0, page - 1))}>◀</button>
			<span class="pageno" aria-live="polite">{pageCount ? `${page + 1} / ${pageCount}` : '—'}</span>
			<button aria-label="Next page" disabled={busy || pageCount === 0 || page + 1 >= pageCount} onclick={() => (page = page + 1)}>▶</button>
		</div>

		<h2>REFRESH INTENT</h2>
		<div class="segmented wrap">
			{#each ['fast', 'interactive', 'quality', 'full'] as i (i)}
				<button class:active={intent === i} onclick={() => (intent = i)}>{i.toUpperCase()}</button>
			{/each}
		</div>

		<h2>REFRESH QUEUE</h2>
		<div class="segmented wrap">
			<button onclick={queueStep}>QUEUE {intent.toUpperCase()}</button>
			<button onclick={runQueue} disabled={queue.length === 0}>RUN {queue.length}</button>
			<button onclick={clearQueue} disabled={queue.length === 0}>CLEAR</button>
		</div>
		{#if queue.length > 0}
			<ol class="queue">
				{#each queue as step, i (i)}
					<li><span class="dim">{step.intent}</span> — {step.label}</li>
				{/each}
			</ol>
		{/if}
		<p class="note">
			The device's controller serialises the refreshes: they cannot overlap, and each one
			costs the panel a frame. The queue runs them one after another against the same glass.
		</p>

		<h2>TIMED REFRESH</h2>
		<label class="check">
			<input type="checkbox" bind:checked={timed} />
			REFRESH EVERY
			<input class="num" type="number" min="1" max="600" bind:value={timedSeconds} />
			SEC
		</label>
		<p class="note">An idle refresh, against the same glass — what the device does when the
			reader leaves the page alone.</p>

		<h2>GLASS</h2>
		<div class="segmented wrap">
			<button onclick={resetGlass}>WIPE THE GLASS</button>
			<button onclick={exportFrames}>EXPORT FRAMES</button>
		</div>
		{#if exported}
			<p class="note">
				Written to <span class="hl">{exported.directory}</span><br />
				glass: <span class="hl">{exported.glass}</span><br />
				target: <span class="hl">{exported.target}</span>
			</p>
		{/if}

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
				<dt>moved px</dt>
				<dd>
					{report.moved_pixels.toLocaleString()}
					<span class="dim">(the panel's own table)</span>
				</dd>
				<dt>ghost px</dt>
				<dd class:warn={report.ghost_pixels > 0}>
					{report.ghost_pixels.toLocaleString()}
					<span class="dim">(the glass differs from the page)</span>
				</dd>
				<dt>session</dt>
				<dd>{report.session_refreshes} refresh(es) on this glass</dd>
				<dt>est. time</dt>
				<dd>
					{report.estimated_ms} ms
					<span class="dim">
						({report.timing_measured ? 'measured on the board' : 'a model, not a measurement'})
					</span>
				</dd>
				<dt>ghost model</dt>
				<dd>
					{#each report.residue as r (r.mode)}
						{r.mode}: {r.residue.toFixed(4)}
						<span class="dim" title={r.provenance}>
							({r.measured ? 'measured on this glass' : 'the project’s own calibration, not a measurement'})
						</span><br />
					{/each}
				</dd>
				<dt>data volume</dt>
				<dd>
					{mib(report.code_bytes)} of codes
					<span class="dim">({report.phases} phases)</span><br />
					{mib(report.total_bytes)} with the window and the lanes
				</dd>
				<dt>escalated</dt>
				<dd class:warn={report.escalated_to_full}>{report.escalated_to_full}</dd>
			</dl>
			<p class="note">
				Refresh times come from the scheduler's placeholder policy, not from the panel. Real
				timings are HARDWARE REQUIRED. The data volume is the device's own: one byte of
				drive codes per source word, per phase, for the whole panel.
			</p>
		{/if}
	</div>
</div>

<style>
	.error {
		margin: 0 0 12px;
		padding: 10px 12px;
		border: 1px solid #6b2f2f;
		background: #1c1010;
		color: #e07a6a;
		overflow-wrap: anywhere;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(280px, 340px);
		gap: 16px;
		align-items: start;
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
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
	.hl {
		color: #37d67a;
	}
	.screen {
		position: relative;
		border: 1px solid #2a3644;
		background: #000;
		line-height: 0;
		margin-top: 6px;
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
	.segmented button:disabled {
		opacity: 0.45;
	}
	.pageno {
		padding: 5px 10px;
		color: #c8d2dc;
		background: #11161d;
		border: 1px solid #223040;
		font-size: 10px;
		letter-spacing: 0.08em;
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
	.num {
		width: 56px;
		background: #11161d;
		border: 1px solid #223040;
		color: #c8d2dc;
		font-size: 10px;
		padding: 3px 4px;
	}
	.queue {
		margin: 6px 0 0;
		padding-left: 18px;
		font-size: 10px;
		color: #c8d2dc;
		line-height: 1.6;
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
