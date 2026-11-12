<script lang="ts">
	import { api, type PreparedImage } from './api';

	/**
	 * The prepared board images.
	 *
	 * The image the owner writes is **one-shot**: the write verb may be used
	 * once per approved image, and the fourth write taught the project what
	 * that costs when one thing is wrong (`E-266`). The file on the disk does
	 * not say what it is — the probe image and the panel image differ by one
	 * compile-time constant, and their hashes cannot be compared by eye
	 * either, because the hash changes with the build path (`E-271`).
	 *
	 * So each image carries a **stamp**, and the manifest embeds it: the
	 * variant, the voltage the image carries **and whether that voltage was
	 * measured**, the source it was built from, and the hashes of the files it
	 * describes.
	 */
	let images = $state<PreparedImage[] | null>(null);

	$effect(() => {
		api.readPreparedImages().then((list) => (images = list));
	});

	/** The voltage the way the chip holds it: `4700 mV (code 470)`. */
	function voltage(image: PreparedImage): string {
		if (image.vcom.mv === null) return image.vcom.state;
		return `${image.vcom.mv} mV (code ${image.vcom.code})`;
	}

	/** Whether the voltage in this image is a measurement or the project's own
	 * default — the difference between a number and a guess. */
	function isMeasured(image: PreparedImage): boolean {
		return image.vcom.measured !== null;
	}

	function bytes(count: number): string {
		return `${count.toLocaleString('en-US')} B`;
	}
</script>

{#if images}
	<div class="panel wide">
		<h2>THE PREPARED IMAGES <span class="dim">what is ready to write, and what it carries</span></h2>
		<p class="note">
			Each image carries a <b>stamp</b> — the variant, the voltage it programs, whether that
			voltage was <b>measured</b>, the source it was built from, and the hashes of the files it
			describes. A stamp whose hash does not match the file on the disk is refused before a
			write, so the image that goes on the device is the image that was checked.
		</p>
		<p class="note">
			<b>The voltage is the number the decision stands on.</b> The probe image carries the
			project's own default (4700 mV) — unconfirmed, because the probe's whole job is to
			measure it. A panel image cannot be built without a measured voltage at all: the kernel
			refuses that build, and so does the gate.
		</p>
	</div>

	{#each images as image (image.id)}
		<div class="panel wide" class:approved={image.status === 'approved'}>
			<h2>
				{image.id}
				<span class="dim">{image.title}</span>
				<span class="badge" class:go={image.status === 'approved'} class:done={image.status === 'written'}>
					{image.status}
				</span>
			</h2>

			<div class="grid">
				<div class="block">
					<div class="k">what it is for</div>
					<p class="v">{image.why}</p>
				</div>
				<div class="block">
					<div class="k">the voltage it carries</div>
					<p class="v" class:unconfirmed={!isMeasured(image)}>
						{voltage(image)}
						{#if isMeasured(image)}
							<span class="dim">· measured {image.vcom.measured}</span>
						{:else}
							<span class="warn">· NOT a measurement</span>
						{/if}
					</p>
				</div>
				<div class="block">
					<div class="k">where it came from</div>
					<p class="v">
						{image.source.commit ?? '—'}
						{#if image.source.branch}<span class="dim">({image.source.branch})</span>{/if}
						<span class="dim">· stamp: {image.stamp_kind}</span>
					</p>
				</div>
				<div class="block">
					<div class="k">where it is</div>
					<p class="v">
						<code>{image.archive}</code>
						{#if !image.archive_present}<span class="warn">· not on this machine</span>{/if}
					</p>
				</div>
			</div>

			{#if image.approval}
				<div class="approval">
					<div class="k">the owner's approval</div>
					<p class="v">
						{image.approval.by} · {image.approval.date}
						<span class="dim">· bound to the hash below</span>
					</p>
					<p class="v scope">{image.approval.scope}</p>
					<p class="v hash">
						sha-256 <code>{image.approval.sha256}</code>
					</p>
				</div>
			{/if}

			<p class="note">
				<b>status:</b> {image.status_note}
				{#if image.written}· written {image.written}{/if}
				{#if image.record}· the record: {image.record}{/if}
				{#if image.features}· features: {image.features}{/if}
			</p>

			<div class="scroll">
				<table class="files">
					<thead>
						<tr>
							<th>file</th>
							<th class="num">bytes</th>
							<th>on this machine</th>
							<th>sha-256</th>
						</tr>
					</thead>
					<tbody>
						{#each image.files as file (file.name)}
							<tr>
								<td class="name">{file.name}</td>
								<td class="num">{bytes(file.bytes)}</td>
								<td class="present" class:here={file.present}>
									{file.present ? 'yes' : 'no'}
								</td>
								<td class="hash">{file.sha256}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
	{/each}

	<div class="panel wide">
		<h2>WHAT THE STAMP IS <span class="dim">and what it does not claim</span></h2>
		<p class="note">
			<b>build</b> — the stamp the build itself wrote: every field in it is machine truth.
			<b>record</b> — a stamp written <em>afterwards</em>, from the project's own record, for an
			image that was built before stamps existed. The hashes are of the files as they are on the
			disk now; the fields such a stamp cannot know are left empty and named as UNKNOWN rather
			than filled with a guess.
		</p>
		<p class="note">
			<b>The console does not re-hash the archives.</b> The gate's check
			(<code>scripts/check-prepared-images.py</code>) and the write's preflight
			(<code>scripts/board-write-preflight.py</code>) do that, where the hashing already is — so
			the "the file on the disk is the one the stamp names" property is machine-checked, not
			displayed.
		</p>
	</div>
{/if}

<style>
	.panel {
		border: 1px solid #1d2530;
		background: #0b0f14;
		padding: 12px;
		margin-bottom: 16px;
	}
	.panel:last-child {
		margin-bottom: 0;
	}
	.panel.approved {
		border-color: #1f6b43;
	}
	h2 {
		font-size: 10px;
		letter-spacing: 0.16em;
		color: #6d7c8c;
		margin: 0 0 8px;
	}
	h2 .dim {
		color: #44505e;
		letter-spacing: 0.08em;
		text-transform: none;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
		gap: 10px 20px;
	}
	.block .k {
		color: #5d6b7a;
		font-size: 9px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		margin-bottom: 2px;
	}
	.block .v {
		margin: 0;
		color: #c8d2dc;
		font-size: 11px;
		line-height: 1.5;
		word-break: break-word;
	}
	.block .v.unconfirmed {
		color: #d6b237;
	}
	.approval {
		margin-top: 12px;
		border-left: 2px solid #1f6b43;
		padding: 1px 0 1px 10px;
	}
	.approval .k {
		color: #5d6b7a;
		font-size: 9px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		margin-bottom: 3px;
	}
	.approval .v {
		margin: 0 0 4px;
		color: #c8d2dc;
		font-size: 11px;
		line-height: 1.5;
		word-break: break-word;
	}
	.approval .scope {
		color: #8fa0b0;
	}
	.approval .hash {
		color: #44505e;
		font-size: 10px;
	}
	.warn {
		color: #9a6a60;
	}
	.dim {
		color: #44505e;
	}
	code {
		color: #8fa0b0;
	}
	.badge {
		display: inline-block;
		margin-left: 8px;
		border: 1px solid #3a4652;
		border-radius: 2px;
		padding: 0 6px;
		font-size: 9px;
		letter-spacing: 0.1em;
		color: #9a6a60;
		text-transform: uppercase;
	}
	.badge.go {
		border-color: #1f6b43;
		color: #37d67a;
	}
	.badge.done {
		border-color: #2a4a6b;
		color: #7fa8c0;
	}
	.scroll {
		overflow-x: auto;
		margin-top: 10px;
	}
	table.files {
		width: 100%;
		border-collapse: collapse;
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
	td {
		padding: 4px 6px 4px 0;
		border-bottom: 1px dotted #151c25;
		vertical-align: top;
	}
	th.num,
	td.num {
		text-align: right;
	}
	td.name {
		color: #c8d2dc;
		white-space: nowrap;
	}
	td.num {
		white-space: nowrap;
	}
	td.hash {
		color: #44505e;
		font-variant-numeric: tabular-nums;
	}
	td.present {
		color: #9a6a60;
	}
	td.present.here {
		color: #37d67a;
	}
	.note {
		margin: 10px 0 0;
		color: #4c5a68;
		font-size: 10px;
		line-height: 1.5;
	}
	.note b {
		color: #8fa0b0;
		font-weight: 600;
	}
</style>
