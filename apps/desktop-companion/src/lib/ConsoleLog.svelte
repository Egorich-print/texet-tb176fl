<script lang="ts">
	import { api, type ConsoleAnalysis, type ConsoleCapture } from './api';

	let pasted = $state<string>('');
	let analysis = $state<ConsoleAnalysis | null>(null);
	let captures = $state<ConsoleCapture[]>([]);
	let showText = $state(false);

	$effect(() => {
		api.readConsoleCaptures().then((c) => (captures = c));
	});

	/** Reads the pasted log and says what it shows. */
	async function analyse() {
		if (!pasted.trim()) {
			analysis = null;
			return;
		}
		analysis = await api.analyseConsoleLog(pasted);
	}

	/** Reads one of the captures on this machine and says what it shows. */
	async function loadCapture(name: string) {
		analysis = await api.readConsoleCapture(name);
	}
</script>

<div class="grid">
	<div class="panel">
		<h2>THE LOG</h2>
		<textarea
			bind:value={pasted}
			placeholder="Paste the console capture here — the watcher's own notes are stripped, and the log is cut into the boots it holds."
			rows="10"
		></textarea>
		<div class="segmented">
			<button onclick={analyse} disabled={!pasted.trim()}>READ IT</button>
		</div>
		<p class="note">
			A capture is the console's own bytes **plus** the watcher's
			`[HH:MM:SS] N bytes (total N)` notes. A note that lands in the middle of a kernel
			line is what shredded the first captures, so the notes are removed — and the line is
			put back together.
		</p>
	</div>

	<div class="panel">
		<h2>CAPTURES ON THIS MACHINE</h2>
		{#if captures.length === 0}
			<p class="note">
				None. The captures are the device's own data and are **not** in the repository
				(<span class="hl">research/device/uart/</span> is git-ignored) — they are wherever
				the watcher wrote them.
			</p>
		{:else}
			<ul class="captures">
				{#each captures as capture (capture.name)}
					<li>
						<button class="name" onclick={() => loadCapture(capture.name)}>
							{capture.name}
						</button>
						<span class="size">{capture.bytes} B</span>
					</li>
				{/each}
			</ul>
			<p class="note">
				Open a capture with the watcher, then paste its text above — the console reads
				pasted text, so it works with a capture from any machine.
			</p>
		{/if}
	</div>

	{#if analysis && analysis.boots.length > 0}
		{#each analysis.boots as boot, index (index)}
			<div class="panel wide">
				<h2>BOOT {index + 1} — {boot.verdict ?? 'NO VERDICT'}</h2>
				<div class="cols">
					<div>
						<table>
							<thead>
								<tr>
									<th>milestone</th>
									<th>detail</th>
								</tr>
							</thead>
							<tbody>
								{#each boot.milestones as milestone (milestone.index)}
									<tr class:seen={milestone.seen} class:missing={!milestone.seen}>
										<td>[{milestone.index.toString().padStart(2, '0')}] {milestone.name}</td>
										<td>{milestone.detail ?? (milestone.seen ? '' : '— not in the log —')}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
					<div>
						<h3>WHAT THE PANEL DID</h3>
						{#if boot.panel_lines.length === 0}
							<p class="note">The log says nothing about the panel.</p>
						{:else}
							<pre class="panel-lines">{#each boot.panel_lines as line (line)}{line}
{/each}</pre>
						{/if}
						{#if boot.stopped_at}
							<p class="note err">
								The boot did not reach <span class="hl">{boot.stopped_at}</span>.
							</p>
						{:else if boot.verdict === 'TB176FL_BOOT_OK'}
							<p class="note ok">All twelve milestones, and the boot's own verdict.</p>
						{/if}
					</div>
				</div>
				<label class="check">
					<input type="checkbox" bind:checked={showText} />
					SHOW THE CLEANED TEXT
				</label>
				{#if showText}
					<pre class="text">{boot.text}</pre>
				{/if}
			</div>
		{/each}
	{/if}
</div>

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 16px;
		align-items: start;
	}
	@media (max-width: 800px) {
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
	.panel.wide {
		grid-column: 1 / -1;
	}
	.panel h2 {
		font-size: 10px;
		letter-spacing: 0.16em;
		color: #6d7c8c;
		margin: 0 0 8px;
	}
	.panel h3 {
		font-size: 10px;
		letter-spacing: 0.16em;
		color: #6d7c8c;
		margin: 0 0 6px;
	}
	textarea {
		width: 100%;
		background: #070a0e;
		border: 1px solid #223040;
		color: #c8d2dc;
		font: inherit;
		font-size: 11px;
		padding: 8px;
		resize: vertical;
	}
	.segmented {
		display: flex;
		gap: 2px;
		margin-top: 6px;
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
	.segmented button:disabled {
		opacity: 0.45;
	}
	.captures {
		list-style: none;
		margin: 0;
		padding: 0;
		font-size: 11px;
	}
	.captures li {
		display: flex;
		justify-content: space-between;
		padding: 3px 0;
		border-bottom: 1px solid #141a22;
	}
	.captures .size {
		color: #4c5a68;
	}
	.captures button.name {
		background: transparent;
		border: 0;
		color: #37d67a;
		padding: 0;
		font: inherit;
		text-align: left;
	}
	.cols {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 16px;
		align-items: start;
	}
	@media (max-width: 600px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 11px;
	}
	th {
		text-align: left;
		font-size: 10px;
		letter-spacing: 0.12em;
		color: #5d6b7a;
		font-weight: 400;
		border-bottom: 1px solid #223040;
		padding: 4px 8px 4px 0;
	}
	td {
		padding: 3px 8px 3px 0;
		border-bottom: 1px solid #141a22;
	}
	tr.seen td:first-child {
		color: #37d67a;
	}
	tr.missing td {
		color: #3d4854;
	}
	pre {
		background: #070a0e;
		border: 1px solid #161d26;
		color: #9aa8b6;
		font-size: 11px;
		padding: 8px;
		margin: 0;
		white-space: pre-wrap;
		word-break: break-word;
		max-height: 320px;
		overflow: auto;
	}
	.panel-lines {
		border-color: #1f6b43;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 10px;
		letter-spacing: 0.1em;
		color: #7d8c9c;
		margin: 10px 0 6px;
	}
	.note {
		margin: 10px 0 0;
		font-size: 10px;
		color: #4c5a68;
		line-height: 1.5;
	}
	.note.ok {
		color: #37d67a;
	}
	.note.err {
		color: #e07a6a;
	}
	.hl {
		color: #37d67a;
	}
</style>
