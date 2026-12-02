<script lang="ts">
	import { api, isTauri } from './lib/api';
	import type { FixtureSummary } from './lib/api';
	import Preview from './lib/Preview.svelte';
	import Reader from './lib/Reader.svelte';
	import SystemInfo from './lib/SystemInfo.svelte';
	import BootDiag from './lib/BootDiag.svelte';
	import Interface from './lib/Interface.svelte';
	import EinkFacts from './lib/EinkFacts.svelte';
	import Registers from './lib/Registers.svelte';
	import Images from './lib/Images.svelte';
	import HardwareTests from './lib/HardwareTests.svelte';
	import ConsoleLog from './lib/ConsoleLog.svelte';

	type View =
		| 'preview'
		| 'panel'
		| 'registers'
		| 'images'
		| 'reader'
		| 'interface'
		| 'system'
		| 'boot'
		| 'tests'
		| 'console';

	let view = $state<View>('preview');
	let fixtures = $state<FixtureSummary[]>([]);
	let fixture = $state<string>('');
	let backendLive = $state<boolean>(isTauri());
	let fixtureError = $state('');

	const views: { id: View; label: string; hint: string }[] = [
		{ id: 'preview', label: 'E-INK PREVIEW', hint: 'simulated panel, dirty regions, ghosting' },
		{
			id: 'panel',
			label: 'E-INK PANEL',
			hint: "this board's panel, waveform container and measured phase table",
		},
		{
			id: 'registers',
			label: 'REGISTERS',
			hint: "the EBC's register map — what the factory writes, and what we write",
		},
		{
			id: 'images',
			label: 'IMAGES',
			hint: 'the prepared board images — what is ready to write, and what voltage it carries',
		},
		{ id: 'reader', label: 'READER', hint: 'document -> IR -> pagination' },
		{
			id: 'interface',
			label: 'INTERFACE',
			hint: "the device's own thirteen screens, its panels and its update zones",
		},
		{ id: 'system', label: 'SYSTEM', hint: 'hardware facts with confidence' },
		{ id: 'boot', label: 'BOOT', hint: 'milestone protocol' },
		{
			id: 'tests',
			label: 'HARDWARE TESTS',
			hint: 'the suite — what has been run, and what still needs the book',
		},
		{
			id: 'console',
			label: 'CONSOLE',
			hint: "a captured log, read back: where the boot stopped and what the panel did",
		},
	];

	$effect(() => {
		api.listFixtures()
			.then((f) => {
				fixtures = f;
				if (!fixture && f.length > 0) fixture = f[0].name;
			})
			.catch((cause) => {
				fixtureError = `Cannot list documents: ${String(cause)}`;
			});
	});

	/** The format of the selected fixture — the backend's answer, not a
	 * second map re-derived here. The frontend used to know four formats
	 * while the parsers knew seven, and the dropdown offered a CSV that was
	 * then parsed as plain text. */
	function formatOf(path: string): string {
		return fixtures.find((f) => f.name === path)?.format ?? 'txt';
	}
</script>

<main>
	<header>
		<div class="brand">
			<span class="mark">▚</span>
			<span class="title">TEXET&nbsp;TB-176FL</span>
			<span class="sub">ENGINEERING CONSOLE</span>
		</div>
		<div class="status">
			<span class="chip" class:live={backendLive} class:mock={!backendLive}>
				{backendLive ? 'BACKEND: LIVE' : 'BACKEND: MOCK'}
			</span>
			<span class="chip">TARGET: ROCKCHIP RK2906</span>
			<span class="chip warn">HARDWARE: PARTIAL</span>
		</div>
	</header>

	<nav>
		{#each views as v (v.id)}
			<button class:active={view === v.id} onclick={() => (view = v.id)} title={v.hint}>
				{v.label}
			</button>
		{/each}
		<div class="spacer"></div>
		<label class="picker">
			DOCUMENT
			<select bind:value={fixture}>
				{#each fixtures as f (f.name)}
					<option value={f.name}>{f.name}</option>
				{/each}
			</select>
		</label>
	</nav>

	<section>
		{#if fixtureError}<p class="error" role="alert">{fixtureError}</p>{/if}
		{#if view === 'preview'}
			<Preview path={fixture} format={formatOf(fixture)} />
		{:else if view === 'panel'}
			<EinkFacts />
		{:else if view === 'registers'}
			<Registers />
		{:else if view === 'images'}
			<Images />
		{:else if view === 'reader'}
			<Reader path={fixture} format={formatOf(fixture)} />
		{:else if view === 'interface'}
			<Interface />
		{:else if view === 'system'}
			<SystemInfo />
		{:else if view === 'boot'}
			<BootDiag />
		{:else if view === 'tests'}
			<HardwareTests />
		{:else}
			<ConsoleLog />
		{/if}
	</section>

	<footer>
		<span>bare-metal Rust 2024 · armv7a-none-eabihf · no_std</span>
		<span class="spacer"></span>
		<span>qemu-verified ≠ hardware-verified</span>
	</footer>
</main>

<style>
	:global(*) {
		box-sizing: border-box;
	}
	:global(body) {
		margin: 0;
		background: #07090c;
		color: #c8d2dc;
		font-family: ui-monospace, 'SF Mono', 'JetBrains Mono', Menlo, Consolas, monospace;
		font-size: 12px;
		line-height: 1.45;
		-webkit-font-smoothing: antialiased;
	}
	:global(h1, h2, h3) {
		margin: 0;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
	:global(button) {
		font: inherit;
		cursor: pointer;
	}
	main {
		display: flex;
		flex-direction: column;
		min-height: 100vh;
	}

	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px 16px;
		padding: 10px 16px;
		border-bottom: 1px solid #1d2530;
		background: linear-gradient(180deg, #0c1116, #090c10);
	}
	.brand {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 4px 10px;
	}
	.mark {
		color: #37d67a;
		font-size: 16px;
	}
	.title {
		font-size: 14px;
		font-weight: 700;
		letter-spacing: 0.14em;
		color: #e6edf3;
	}
	.sub {
		font-size: 10px;
		letter-spacing: 0.22em;
		color: #5d6b7a;
	}
	.status {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-left: auto;
	}
	.chip {
		border: 1px solid #223040;
		border-radius: 2px;
		padding: 2px 8px;
		font-size: 10px;
		letter-spacing: 0.1em;
		color: #7d8c9c;
	}
	.chip.live {
		border-color: #1f6b43;
		color: #37d67a;
	}
	.chip.mock {
		border-color: #6b5a1f;
		color: #d6b237;
	}
	.chip.warn {
		border-color: #6b2f2f;
		color: #e07a6a;
	}

	nav {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 2px;
		padding: 0 8px;
		border-bottom: 1px solid #1d2530;
		background: #0a0e13;
	}
	nav button {
		flex: 0 0 auto;
		background: transparent;
		border: 0;
		border-bottom: 2px solid transparent;
		color: #6d7c8c;
		padding: 9px 10px;
		letter-spacing: 0.1em;
		font-size: 11px;
		white-space: nowrap;
	}
	nav button:hover {
		color: #c8d2dc;
	}
	nav button.active {
		color: #37d67a;
		border-bottom-color: #37d67a;
	}
	.spacer {
		flex: 1;
	}
	.picker {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
		padding: 5px 8px;
		font-size: 10px;
		letter-spacing: 0.14em;
		color: #5d6b7a;
	}
	.picker select {
		min-width: 0;
		max-width: 280px;
		background: #11161d;
		color: #c8d2dc;
		border: 1px solid #223040;
		border-radius: 2px;
		padding: 4px 6px;
		font: inherit;
	}

	section {
		flex: 1;
		min-width: 0;
		padding: 16px;
	}
	.error {
		margin: 0 0 12px;
		padding: 10px 12px;
		border: 1px solid #6b2f2f;
		background: #1c1010;
		color: #e07a6a;
		overflow-wrap: anywhere;
	}

	footer {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		padding: 8px 16px;
		border-top: 1px solid #1d2530;
		color: #4c5a68;
		font-size: 10px;
		letter-spacing: 0.08em;
	}
	@media (max-width: 700px) {
		.status {
			margin-left: 0;
		}
		.picker {
			width: 100%;
		}
		.picker select {
			flex: 1;
			max-width: none;
		}
		section {
			padding: 10px;
		}
	}
</style>
