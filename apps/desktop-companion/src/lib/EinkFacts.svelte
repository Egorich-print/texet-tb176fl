<script lang="ts">
	import { api, type EinkFacts } from './api';

	/**
	 * This board's E-Ink facts.
	 *
	 * The native path answers out of `crates/platform-rk29` — the crate the
	 * firmware uses — so what is shown here is what the hardware does: the
	 * panel the reader actually carries, the container the loader stages into
	 * the EBC window, and the measured phase table of that container.
	 *
	 * The browser's fallback is generated from the same crate, so the two
	 * paths cannot show different numbers.
	 */
	let facts = $state<EinkFacts | null>(null);

	$effect(() => {
		api.boardEinkFacts().then((f) => (facts = f));
	});

	/** A band as the driver sees it: `0–2 °C`. */
	function bandLabel(min: number, max: number): string {
		return `${min}–${max}`;
	}

	/** An address the way the board's own documents write it: `0x6BE00000`. */
	function hex(value: number): string {
		return `0x${value.toString(16).toUpperCase().padStart(8, '0')}`;
	}

	/** The modes that read one waveform path. */
	function modesOn(path: string): string {
		const modes = facts?.modes.filter((m) => m.path === path) ?? [];
		return modes.map((m) => m.vendor_name).join(', ');
	}
</script>

{#if facts}
	<div class="grid">
		<div class="panel">
			<h2>THE PANEL <span class="dim">the one this reader carries</span></h2>
			<table>
				<tbody>
					<tr>
						<td class="k">model</td>
						<td class="v">{facts.panel_model}</td>
					</tr>
					<tr>
						<td class="k">panel code</td>
						<td class="v">{facts.panel_code}</td>
					</tr>
					<tr>
						<td class="k">source</td>
						<td class="v dim">the container's own header, at <code>+0x2C</code></td>
					</tr>
				</tbody>
			</table>
			<p class="note">
				The panel code ends the string with <code>0x1F</code>. <code>ED060SCET1</code> is the
				800 × 600 SCE panel of the V220 <code>C200</code> family — <em>not</em> the
				<code>ED060XC5</code> of Rockchip's OEM reference file, which describes a different
				panel. The device drives it in portrait, 600 × 800 (see the SYSTEM view).
			</p>
		</div>

		<div class="panel">
			<h2>THE WAVEFORM CONTAINER <span class="dim">what the loader stages</span></h2>
			<table>
				<tbody>
					<tr>
						<td class="k">version</td>
						<td class="v">{facts.container_version}</td>
					</tr>
					<tr>
						<td class="k">magic</td>
						<td class="v">{facts.container_magic} <span class="dim">at +8</span></td>
					</tr>
					<tr>
						<td class="k">size</td>
						<td class="v">
							{facts.container_total_bytes.toLocaleString('en-US')} B
							<span class="dim">
								= payload {facts.container_payload_bytes.toLocaleString('en-US')} B
								(0x{facts.container_payload_bytes.toString(16).toUpperCase()}) + 4 B CRC-32
							</span>
						</td>
					</tr>
					<tr>
						<td class="k">EBC window</td>
						<td class="v">
							{hex(facts.ebc_window_base)} <span class="dim">· second copy</span>
							{hex(facts.ebc_window_copy)}
						</td>
					</tr>
					<tr>
						<td class="k">SHA-256</td>
						<td class="v"><code class="sha">{facts.container_sha256}</code></td>
					</tr>
				</tbody>
			</table>
			<p class="note">
				The loader puts the <em>complete</em> container into the 1 MiB EBC window before any
				kernel runs — twice, 256 KiB apart — so a kernel needs no NAND reader at all: it
				parses the container where it lies.
			</p>
		</div>
	</div>

	<div class="panel wide">
		<h2>
			PHASE TABLE <span class="dim">measured — phases per refresh, by mode and panel temperature</span>
		</h2>
		<div class="scroll">
			<table class="phases">
				<thead>
					<tr>
						<th class="num">id</th>
						<th>vendor name</th>
						<th>kind</th>
						<th>path</th>
						{#each facts.bands as band (band.index)}
							<th class="num band">{bandLabel(band.min_c, band.max_c)}</th>
						{/each}
					</tr>
				</thead>
				<tbody>
					{#each facts.modes as mode (mode.id)}
						<tr class:empty={!mode.usable}>
							<td class="num id">{mode.id}</td>
							<td class="name">{mode.vendor_name}</td>
							<td class="dim">{mode.kind}</td>
							<td class="path">
								{mode.path}
								<span class="dim">{mode.temp_table}</span>
								{#if !mode.usable}<span class="badge bad">NO WAVEFORM</span>{/if}
							</td>
							{#each mode.phases as count, i (i)}
								<td class="num n" class:zero={count === 0}>{count}</td>
							{/each}
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		<p class="note">
			Column headers are the panel temperature in °C: the driver clamps it to 0…49 and picks
			the record whose band covers it. A row is a <em>mode</em>; the <b>path</b> column says
			which of the container's five waveform tables it reads — the driver's own mapping
			(<code>ModePath::for_mode_id</code>), not the console's.
		</p>
		<p class="note warn">
			<b>Mode 3 is empty on this panel.</b> Its path (<code>Mode3</code>, table
			<code>0x151</code>) is a zeroed region in this board's container, so every band declares
			0 phases — <code>EPD_PART_GLD16</code> is <em>not selectable here</em>, whatever the
			vendor's enum says about it.
		</p>
		<p class="note">
			<b>Phases are not a measure of aggressiveness.</b> The count is comparable
			<em>within</em> one path; the paths are different vendor waveform families with
			different structure — <code>EPD_FULL_GC16</code> runs 10 phases at 22 °C while
			<code>EPD_PART_GC16</code> runs 54. Which mode reads which table is the driver's
			business.
		</p>
		<ul class="paths">
			{#each ['Mode1', 'Mode2', 'Mode3', 'Mode4', 'Default'] as path (path)}
				<li>
					<span class="pname">{path}</span>
					<span class="dim">{modesOn(path)}</span>
				</li>
			{/each}
		</ul>
	</div>
{/if}

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
		gap: 16px;
		margin-bottom: 16px;
	}
	.panel {
		border: 1px solid #1d2530;
		background: #0b0f14;
		padding: 12px;
	}
	h2 {
		font-size: 10px;
		letter-spacing: 0.16em;
		color: #6d7c8c;
		margin: 0 0 8px;
	}
	.dim {
		color: #44505e;
		letter-spacing: 0.08em;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 11px;
	}
	td {
		padding: 4px 8px 4px 0;
		border-bottom: 1px dotted #151c25;
		vertical-align: top;
	}
	td.k {
		color: #7d8c9c;
		white-space: nowrap;
	}
	td.v {
		color: #c8d2dc;
		word-break: break-word;
	}
	code {
		color: #8fa0b0;
	}
	code.sha {
		font-size: 10px;
		letter-spacing: 0.04em;
		color: #7fa8c0;
	}

	.scroll {
		overflow-x: auto;
	}
	table.phases {
		font-size: 10px;
	}
	th {
		text-align: left;
		color: #5d6b7a;
		font-weight: 500;
		font-size: 9px;
		letter-spacing: 0.08em;
		border-bottom: 1px solid #1d2530;
		padding: 4px 6px 4px 0;
		white-space: nowrap;
	}
	th.num,
	td.num {
		text-align: right;
	}
	th.band {
		color: #6d7c8c;
	}
	td.id {
		color: #44505e;
	}
	td.name {
		color: #c8d2dc;
		white-space: nowrap;
	}
	td.path {
		color: #9fb4c4;
		white-space: nowrap;
	}
	td.n {
		color: #c8d2dc;
		font-variant-numeric: tabular-nums;
	}
	td.n.zero {
		color: #e07a6a;
	}
	tr.empty td.name {
		color: #e07a6a;
	}
	.badge {
		display: inline-block;
		border: 1px solid;
		border-radius: 2px;
		padding: 0 5px;
		font-size: 9px;
		letter-spacing: 0.08em;
		white-space: nowrap;
	}
	.badge.bad {
		border-color: #6b2f2f;
		color: #e07a6a;
	}
	.note {
		margin: 10px 0 0;
		color: #4c5a68;
		font-size: 10px;
		line-height: 1.5;
	}
	.note.warn {
		color: #9a6a60;
	}
	.note b {
		color: #8fa0b0;
		font-weight: 600;
	}
	.paths {
		list-style: none;
		margin: 10px 0 0;
		padding: 0;
		font-size: 10px;
	}
	.paths li {
		display: flex;
		gap: 10px;
		align-items: baseline;
		padding: 2px 0;
		border-bottom: 1px solid #141b23;
	}
	.pname {
		color: #9fb4c4;
		min-width: 7ch;
	}
</style>
