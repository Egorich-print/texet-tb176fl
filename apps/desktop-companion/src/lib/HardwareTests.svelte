<script lang="ts">
	import { api, type HardwareTest } from './api';

	let tests = $state<HardwareTest[]>([]);
	let error = $state<string>('');
	/** The test whose procedure is open. */
	let open = $state<string>('');

	$effect(() => {
		api
			.readHardwareTests()
			.then((t) => (tests = t))
			.catch((e) => (error = String(e)));
	});

	/** How many of each status the suite has. */
	function count(status: string): number {
		return tests.filter((t) => t.status === status).length;
	}

	/** The tests the book is still needed for. */
	let pending = $derived(tests.filter((t) => t.status !== 'PASS' && t.status !== 'PARTIAL'));

	function isPending(test: HardwareTest): boolean {
		return test.status !== 'PASS' && test.status !== 'PARTIAL';
	}
</script>

<div class="grid">
	<div class="panel">
		<h2>THE SUITE</h2>
		<div class="counts">
			<span class="chip pass">{count('PASS')} PASS</span>
			<span class="chip partial">{count('PARTIAL')} PARTIAL</span>
			<span class="chip pending">{pending.length} NEED THE BOOK</span>
		</div>
		<p class="note">
			The suite's manifest is its single source of truth, and its rules are machine-checked
			(<span class="hl">scripts/check-hardware-tests.sh</span>): a test may claim a result only
			with evidence, and never the other way round. The tests below that still need the book
			are the ones a session with the device answers.
		</p>
		{#if error}
			<p class="note err">{error}</p>
		{/if}
	</div>

	<div class="panel">
		<h2>WHAT THE BOOK MUST ANSWER</h2>
		{#if pending.length === 0}
			<p class="note">Nothing is waiting for the device.</p>
		{:else}
			<ul class="pending">
				{#each pending as test (test.id)}
					<li>
						<button class="row" onclick={() => (open = open === test.id ? '' : test.id)}>
							<span class="id">{test.id}</span>
							<span class="cat">{test.category}</span>
							<span class="title">{test.title}</span>
							<span class="status">{test.status}</span>
						</button>
						{#if open === test.id}
							<div class="detail">
								<p><span class="hl">probes</span> — {test.probes}</p>
								<p><span class="hl">how</span> — {test.how}</p>
								{#if test.settles.length > 0}
									<p><span class="hl">settles</span> — {test.settles.join(', ')}</p>
								{/if}
							</div>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</div>

	<div class="panel wide">
		<h2>ALL FOURTEEN</h2>
		<table>
			<thead>
				<tr>
					<th>id</th>
					<th>category</th>
					<th>title</th>
					<th>status</th>
					<th>result</th>
				</tr>
			</thead>
			<tbody>
				{#each tests as test (test.id)}
					<tr>
						<td class="id">{test.id}</td>
						<td>{test.category}</td>
						<td>{test.title}</td>
						<td
							class:pass={test.status === 'PASS'}
							class:partial={test.status === 'PARTIAL'}
							class:pending={isPending(test)}
						>
							{test.status}
						</td>
						<td class="result">{test.result ?? '—'}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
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
		overflow-x: auto;
	}
	.panel h2 {
		font-size: 10px;
		letter-spacing: 0.16em;
		color: #6d7c8c;
		margin: 0 0 8px;
	}
	.counts {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.chip {
		border: 1px solid #223040;
		border-radius: 2px;
		padding: 3px 8px;
		font-size: 10px;
		letter-spacing: 0.1em;
		color: #7d8c9c;
	}
	.chip.pass {
		border-color: #1f6b43;
		color: #37d67a;
	}
	.chip.partial {
		border-color: #6b5a1f;
		color: #d6b237;
	}
	.chip.pending {
		border-color: #6b2f2f;
		color: #e07a6a;
	}
	.pending {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.pending li {
		border-bottom: 1px solid #161d26;
	}
	.row {
		display: grid;
		grid-template-columns: 48px 64px 1fr auto;
		gap: 8px;
		align-items: baseline;
		width: 100%;
		background: transparent;
		border: 0;
		color: #c8d2dc;
		text-align: left;
		padding: 6px 0;
		font: inherit;
	}
	.id {
		color: #5d6b7a;
	}
	.cat {
		color: #44505e;
		font-size: 10px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}
	.status {
		color: #e07a6a;
		font-size: 10px;
		letter-spacing: 0.08em;
	}
	.detail {
		padding: 0 0 10px 48px;
		font-size: 11px;
		color: #9aa8b6;
	}
	.detail p {
		margin: 2px 0;
		line-height: 1.5;
	}
	.hl {
		color: #37d67a;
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
		padding: 5px 8px 5px 0;
		border-bottom: 1px solid #141a22;
		vertical-align: top;
	}
	td.pass {
		color: #37d67a;
	}
	td.partial {
		color: #d6b237;
	}
	td.pending {
		color: #e07a6a;
	}
	td.result {
		color: #6d7c8c;
	}
	.note {
		margin: 10px 0 0;
		font-size: 10px;
		color: #4c5a68;
		line-height: 1.5;
	}
	.note.err {
		color: #e07a6a;
	}
</style>
