<script lang="ts">
	import { api, type ScreenLayout, type PanelPlacement } from './api';

	/**
	 * The device's own interface, drawn from the same model the firmware
	 * uses (`crates/ui-model`): the thirteen screens, the panels each is made
	 * of, where they sit on the real 600×800 panel, and which of them may be
	 * refreshed on their own.
	 *
	 * The touch emulation is the model's hit test, not a re-implementation:
	 * clicking a panel asks the model which panel is under the point.
	 */
	let layouts = $state<ScreenLayout[]>([]);
	let screen = $state('HOME');
	let hit = $state<string>('');
	/** What the last touch **means**, in the model's own words. */
	let meaning = $state<string>('');
	let showZones = $state(true);
	/** The touch cursor, in panel coordinates. */
	let cursor = $state<{ x: number; y: number } | undefined>(undefined);

	const current = $derived(layouts.find((l) => l.screen === screen));

	$effect(() => {
		api.readUiLayout().then((l) => {
			layouts = l;
		});
	});

	/**
	 * The panel under a point — **the model's** hit test, asked through the
	 * backend (`texet_ui_model::Layout::panel_at`).
	 *
	 * It used to be re-implemented here in TypeScript, while the firmware
	 * had no hit test at all — so the promise that the console "cannot
	 * disagree with the firmware about what is under the finger" was empty.
	 * Both now ask the same function.
	 */
	async function panelAt(x: number, y: number): Promise<PanelPlacement | null> {
		const l = current;
		if (!l) return null;
		return await api.panelAt(l.screen, Math.round(x), Math.round(y));
	}

	function onPanelClick(e: MouseEvent) {
		// A keyboard activation of the button reports a click with no
		// pointer position (`detail === 0`); the key handler has already
		// reported the panel under the cursor, so this one is ignored.
		if (e.detail === 0) return;
		const el = e.currentTarget as HTMLElement;
		const rect = el.getBoundingClientRect();
		const l = current;
		if (!l) return;
		const x = ((e.clientX - rect.left) / rect.width) * l.width;
		const y = ((e.clientY - rect.top) / rect.height) * l.height;
		cursor = { x, y };
		report(x, y);
	}

	/**
	 * The keyboard equivalent of the click: the arrow keys move a cursor
	 * over the panel and Enter reports the panel under it.
	 *
	 * The touch emulation must not be mouse-only — the same question ("which
	 * panel is under this point?") has to be answerable without a pointer,
	 * and the model's hit test answers it either way.
	 */
	function onPanelKey(e: KeyboardEvent) {
		const l = current;
		if (!l) return;
		const step = e.shiftKey ? 1 : 10;
		// The cursor starts where the pointer was; before the first click
		// there is none, so the keyboard starts at the panel's top-left
		// rather than throwing.
		let { x, y } = cursor ?? { x: 0, y: 0 };
		switch (e.key) {
			case 'ArrowLeft':
				x = Math.max(0, x - step);
				break;
			case 'ArrowRight':
				x = Math.min(l.width - 1, x + step);
				break;
			case 'ArrowUp':
				y = Math.max(0, y - step);
				break;
			case 'ArrowDown':
				y = Math.min(l.height - 1, y + step);
				break;
			case 'Enter':
			case ' ':
				report(x, y);
				e.preventDefault();
				return;
			default:
				return;
		}
		e.preventDefault();
		cursor = { x, y };
		report(x, y);
	}

	async function report(x: number, y: number) {
		const l = current;
		if (!l) return;
		const p = await panelAt(x, y);
		hit = p
			? `${p.panel} @ ${p.x},${p.y} ${p.w}×${p.h} · ${p.zone} · ${p.touchable ? 'TOUCHABLE' : 'STATUS'}`
			: `NO PANEL AT ${Math.round(x)},${Math.round(y)}`;
		// And what the device would *do* about it — the model's navigation
		// rules, the same ones the firmware asks. Without this the console
		// says only what is under the finger, not what the finger means.
		const nav = await api.navigate(l.screen, Math.round(x), Math.round(y));
		meaning = nav.target ? `${nav.action} → ${nav.target}` : nav.action;
	}
</script>

<div class="grid">
	<div class="panel">
		<h2>DEVICE INTERFACE <span class="dim">{current ? `${current.width}×${current.height} · 4bpp` : '…'}</span></h2>
		<div class="screen">
			<button
				class="touch"
				type="button"
				onclick={onPanelClick}
				onkeydown={onPanelKey}
				aria-label="Device interface layout. Arrow keys move the touch cursor, Enter reports the panel under it."
			>
				<svg
					viewBox="0 0 {current?.width ?? 600} {current?.height ?? 800}"
					preserveAspectRatio="xMidYMid meet"
					aria-hidden="true"
				>
					<rect x="0" y="0" width={current?.width ?? 600} height={current?.height ?? 800} fill="#000" />
					{#each current?.panels ?? [] as p (p.panel + p.x + '-' + p.y)}
						<rect
							x={p.x}
							y={p.y}
							width={p.w}
							height={p.h}
							fill={p.zone === 'Partial' ? '#111a22' : '#151219'}
							stroke={p.zone === 'Partial' ? '#2f6f8f' : '#5a4260'}
							stroke-width="2"
							stroke-dasharray={p.zone === 'Partial' ? '0' : '8 6'}
						/>
						<text x={p.x + 12} y={p.y + 26} fill="#7fa8c0" font-size="18" font-family="monospace">
							{p.panel}
						</text>
						{#if showZones}
							<text x={p.x + 12} y={p.y + 48} fill="#3d5a6b" font-size="14" font-family="monospace">
								{p.zone.toUpperCase()}{p.touchable ? '' : ' · STATUS'}
							</text>
						{/if}
					{/each}
					{#if cursor}
						<line x1={cursor.x} y1="0" x2={cursor.x} y2={current?.height ?? 800} stroke="#c58b3a" stroke-width="1" />
						<line x1="0" y1={cursor.y} x2={current?.width ?? 600} y2={cursor.y} stroke="#c58b3a" stroke-width="1" />
					{/if}
				</svg>
			</button>
		</div>
		<p class="hint">
			Click the panel to emulate a touch — or use the arrow keys and Enter. The hit test is the model's, not
			a second implementation of it, and the second line says what the touch <em>means</em>: the model's own
			navigation rules, the same ones the firmware asks.
		</p>
	</div>

	<div class="panel side">
		<h2>SCREEN</h2>
		<div class="segmented wrap">
			{#each layouts as l (l.screen)}
				<button class:active={screen === l.screen} onclick={() => (screen = l.screen)}>
					{l.screen}
				</button>
			{/each}
		</div>

		<label class="check">
			<input type="checkbox" bind:checked={showZones} />
			SHOW UPDATE ZONES
		</label>

		<h2>TOUCH</h2>
		<p class="readout">{hit || '—'}</p>
		<p class="readout">{meaning || '—'}</p>

		<h2>PANELS</h2>
		<ul class="panels">
			{#each current?.panels ?? [] as p (p.panel)}
				<li>
					<span class="pname">{p.panel}</span>
					<span class="dim">{p.x},{p.y} · {p.w}×{p.h}</span>
					<span class="zone" class:partial={p.zone === 'Partial'}>{p.zone}</span>
				</li>
			{/each}
		</ul>

		<p class="note">
			Solid outline: the panel may take a partial update. Dashed: it belongs to the whole screen.
			The system header is a status line, not a control, so it may be short — everything the user
			can hit is at least 64 px.
		</p>
	</div>
</div>

<style>
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 340px);
		gap: 16px;
		align-items: start;
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.panel {
		min-width: 0;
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
		border: 1px solid #2a3644;
		background: #000;
		line-height: 0;
	}
	.touch {
		display: block;
		width: 100%;
		padding: 0;
		border: 0;
		background: #000;
		cursor: crosshair;
	}
	.touch:focus-visible {
		outline: 2px solid #c58b3a;
		outline-offset: -2px;
	}
	svg {
		width: 100%;
		height: auto;
		display: block;
	}
	.segmented {
		display: flex;
		gap: 4px;
	}
	.segmented.wrap {
		flex-wrap: wrap;
	}
	.segmented button {
		flex: 0 0 auto;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 10px;
		letter-spacing: 0.1em;
		color: #6d7c8c;
		margin-top: 10px;
	}
	.readout {
		font-family: monospace;
		font-size: 11px;
		color: #7fa8c0;
		min-height: 1.4em;
		margin: 4px 0 0;
	}
	.panels {
		list-style: none;
		margin: 4px 0 0;
		padding: 0;
		font-size: 10px;
		font-family: monospace;
	}
	.panels li {
		display: flex;
		gap: 8px;
		align-items: baseline;
		padding: 2px 0;
		border-bottom: 1px solid #141b23;
	}
	.pname {
		color: #9fb4c4;
		min-width: 15ch;
	}
	.zone {
		color: #6b5570;
	}
	.zone.partial {
		color: #3f87a8;
	}
	.hint,
	.note {
		font-size: 10px;
		color: #55636f;
		line-height: 1.5;
		margin: 8px 0 0;
	}
</style>
