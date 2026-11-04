<script lang="ts">
	import { api, type ScreenLayout, type PanelPlacement } from './api';

	/**
	 * The device's own interface, drawn from the same model the firmware
	 * uses (`crates/ui-model`): the twelve screens, the panels each is made
	 * of, where they sit on the real 800×600 panel, and which of them may be
	 * refreshed on their own.
	 *
	 * The touch emulation is the model's hit test, not a re-implementation:
	 * clicking a panel asks the model which panel is under the point.
	 */
	let layouts = $state<ScreenLayout[]>([]);
	let screen = $state('HOME');
	let hit = $state<string>('');
	let showZones = $state(true);

	const current = $derived(layouts.find((l) => l.screen === screen));

	$effect(() => {
		api.readUiLayout().then((l) => {
			layouts = l;
		});
	});

	function panelAt(x: number, y: number): PanelPlacement | undefined {
		const l = current;
		if (!l) return undefined;
		// Later panels are drawn on top, so hit-test them in reverse.
		return [...l.panels].reverse().find((p) => x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h);
	}

	function onPanelClick(e: MouseEvent) {
		const el = e.currentTarget as HTMLElement;
		const rect = el.getBoundingClientRect();
		const l = current;
		if (!l) return;
		const x = ((e.clientX - rect.left) / rect.width) * l.width;
		const y = ((e.clientY - rect.top) / rect.height) * l.height;
		const p = panelAt(x, y);
		hit = p
			? `${p.panel} @ ${p.x},${p.y} ${p.w}×${p.h} · ${p.zone} · ${p.touchable ? 'TOUCHABLE' : 'STATUS'}`
			: `NO PANEL AT ${Math.round(x)},${Math.round(y)}`;
	}
</script>

<div class="grid">
	<div class="panel">
		<h2>DEVICE INTERFACE <span class="dim">{current ? `${current.width}×${current.height} · 4bpp` : '…'}</span></h2>
		<div class="screen">
			<svg
				viewBox="0 0 {current?.width ?? 800} {current?.height ?? 600}"
				preserveAspectRatio="xMidYMid meet"
				onclick={onPanelClick}
			>
				<rect x="0" y="0" width={current?.width ?? 800} height={current?.height ?? 600} fill="#000" />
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
			</svg>
		</div>
		<p class="hint">
			Click the panel to emulate a touch. The hit test is the model's, not a second implementation of
			it.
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
		border: 1px solid #2a3644;
		background: #000;
		line-height: 0;
	}
	svg {
		width: 100%;
		height: auto;
		display: block;
		cursor: crosshair;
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
