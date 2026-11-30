<script lang="ts">
	import { api, type RegisterMap } from './api';

	/**
	 * The EBC register map.
	 *
	 * Two sources, both the project's own:
	 *
	 * * the **map** — `crates/platform-rk29/src/regs.rs`, the crate the
	 *   firmware uses. Each row's offset *is* the constant (`TOP_CTRL`,
	 *   `SCAN_CTRL`, …), so the address shown here is the firmware's own
	 *   address and cannot drift from it;
	 * * the **sequence** — the driver's own recording, pinned in
	 *   `tests/golden/panel-sequence.txt` and checked against the driver by
	 *   the gate. It is what our driver writes, in order, with what values.
	 *
	 * The factory's own role is the third column: when the factory's driver
	 * writes the register — at bring-up, at power-up, per frame — and where
	 * that claim comes from.
	 */
	let map = $state<RegisterMap | null>(null);

	$effect(() => {
		api.boardRegisterMap().then((m) => (map = m));
	});

	/** An address the way the board's own documents write it: `0x10114000`. */
	function hex(value: number, digits = 8): string {
		return `0x${value.toString(16).toUpperCase().padStart(digits, '0')}`;
	}

	/** The write numbers at which our driver writes a register: `6, 13, 15`. */
	function positions(row: { ours_at: number[] }): string {
		return row.ours_at.join(', ');
	}
</script>

{#if map}
	<div class="grid">
		<div class="panel">
			<h2>THE CONTROLLER <span class="dim">the EBC block</span></h2>
			<table>
				<tbody>
					<tr>
						<td class="k">base</td>
						<td class="v">{hex(map.base)} <span class="dim">· {hex(map.size, 5)} bytes</span></td>
					</tr>
					<tr>
						<td class="k">interrupt</td>
						<td class="v">IRQ {map.irq} <span class="dim">· shared by the controller and its DSP</span></td>
					</tr>
					<tr>
						<td class="k">DSP RAM</td>
						<td class="v">
							{hex(map.dsp_ram_base)} <span class="dim">· {hex(map.dsp_ram_size, 4)} bytes</span>
						</td>
					</tr>
					<tr>
						<td class="k">waveform window</td>
						<td class="v">
							{hex(map.waveform_window_base)}
							<span class="dim">· {(map.waveform_window_size / 1024).toLocaleString('en-US')} KiB</span>
						</td>
					</tr>
					<tr>
						<td class="k">framebuffer window</td>
						<td class="v">
							{hex(map.framebuffer_window_base)}
							<span class="dim">· {(map.framebuffer_window_size / 1024 / 1024).toLocaleString('en-US')} MiB</span>
						</td>
					</tr>
				</tbody>
			</table>
			<p class="note">
				The block is the <code>"ebc reg"</code> resource of the factory kernel's board data; the
				IRQ number and the base agree with the public RK2918 tree. The two windows are the
				board's RAM the loader stages into — the waveform container on top, the frame below.
			</p>
		</div>
	</div>

	<div class="panel wide">
		<h2>THE REGISTERS <span class="dim">what the factory writes, what we write</span></h2>
		<p class="note">
			<b>factory</b> — when the factory's own driver writes the register. <b>ours</b> — how
			often <em>our</em> driver writes it in one full refresh, and at which writes.
		</p>
		<div class="scroll">
			<table class="regs">
				<thead>
					<tr>
						<th class="num">offset</th>
						<th class="num">address</th>
						<th>register</th>
						<th>factory</th>
						<th class="num">ours</th>
						<th class="num">at</th>
						<th>confidence</th>
					</tr>
				</thead>
				<tbody>
					{#each map.registers as row (row.offset)}
						<tr class:untouched={row.ours === 0}>
							<td class="num off">{hex(row.offset, 2)}</td>
							<td class="num addr">{hex(row.address)}</td>
							<td class="name">
								{row.name}
								<span class="what">{row.what}</span>
								<span class="src">{row.source}</span>
							</td>
							<td class="factory">{row.factory}</td>
							<td class="num ours">{row.ours === 0 ? '—' : row.ours}</td>
							<td class="num at">{positions(row)}</td>
							<td class="conf">
								<span class="badge" class:good={row.confidence === 'VERIFIED'}>{row.confidence}</span>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		<p class="note">
			<b>The border registers are named on purpose.</b> The factory's own
			<code>ebc_border_set</code> clears them — and its operation-table slot is never
			called, so <em>nobody</em> writes them. A map that hid them would hide that
			difference too.
		</p>
	</div>

	<div class="panel wide">
		<h2>
			THE DRIVER'S SEQUENCE
			<span class="dim">one full refresh — the driver's own recording, in order</span>
		</h2>
		{#if map.sequence.length > 0}
			<div class="scroll">
				<table class="seq">
					<thead>
						<tr>
							<th class="num">#</th>
							<th class="num">offset</th>
							<th class="num">address</th>
							<th>register</th>
							<th class="num">value</th>
						</tr>
					</thead>
					<tbody>
						{#each map.sequence as write (write.index)}
							<tr>
								<td class="num idx">{write.index}</td>
								<td class="num off">{hex(write.offset, 2)}</td>
								<td class="num addr">{hex(write.address)}</td>
								<td class="name">{write.name}</td>
								<td class="num val">{write.value}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<p class="note">
				{map.sequence_source}. The writes are the <em>driver's</em> own, captured through the
				recording HAL — the file is regenerated from the driver and the gate fails when the two
				disagree.
			</p>
			<p class="note warn">
				<b>The image address is a runtime address.</b> The recording uses a fixed, usable
				stand-in (<code>0x6044F330</code>) because on the board it is a kernel-heap address in
				System RAM; the register itself is written as it is — the factory's
				<code>+0xA0000000</code> is <em>its</em> virtual→physical conversion, and this kernel
				is linked at a physical address.
			</p>
			<p class="note">
				<b>What the map leaves out is deliberate.</b> Offsets nobody has verified do not
				appear (ADR 0009): a register this project cannot name is better absent than guessed.
				What bit 27 of <code>0x08</code> or bit 0 of <code>0x00</code> <em>mean</em> is still
				unknown — the bytes are known, their meaning is not.
			</p>
		{:else}
			<p class="note warn">{map.sequence_source}</p>
		{/if}
	</div>
{/if}

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(360px, 100%), 1fr));
		gap: 16px;
		margin-bottom: 16px;
	}
	.panel {
		min-width: 0;
		border: 1px solid #1d2530;
		background: #0b0f14;
		padding: 12px;
		margin-bottom: 16px;
	}
	.panel:last-child {
		margin-bottom: 0;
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

	.scroll {
		overflow-x: auto;
	}
	table.regs,
	table.seq {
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
		position: sticky;
		top: 0;
		background: #0b0f14;
	}
	th.num,
	td.num {
		text-align: right;
	}
	td.off {
		color: #7fa8c0;
	}
	td.addr {
		color: #44505e;
	}
	td.name {
		color: #c8d2dc;
		white-space: nowrap;
	}
	td.name .what {
		display: block;
		color: #6d7c8c;
		white-space: normal;
		font-size: 9px;
		line-height: 1.45;
		max-width: 46ch;
	}
	td.name .src {
		display: block;
		color: #3f4b58;
		font-size: 9px;
	}
	td.factory {
		color: #9fb4c4;
		font-size: 9px;
		max-width: 22ch;
	}
	td.ours {
		color: #37d67a;
		font-variant-numeric: tabular-nums;
	}
	td.at {
		color: #5d6b7a;
		font-variant-numeric: tabular-nums;
	}
	tr.untouched td.ours,
	tr.untouched td.name {
		color: #e07a6a;
	}
	td.idx {
		color: #44505e;
	}
	td.val {
		color: #c8d2dc;
		font-variant-numeric: tabular-nums;
	}
	.badge {
		display: inline-block;
		border: 1px solid #3a4652;
		border-radius: 2px;
		padding: 0 5px;
		font-size: 9px;
		letter-spacing: 0.08em;
		color: #9a6a60;
		white-space: nowrap;
	}
	.badge.good {
		border-color: #1f6b43;
		color: #37d67a;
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
</style>
