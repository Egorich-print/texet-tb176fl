<script lang="ts">
	import { api, type Fact } from './api';

	let facts = $state<Fact[]>([]);

	$effect(() => {
		api.readHardwareFacts().then((f) => (facts = f));
	});

	function tone(c: string): string {
		if (c.startsWith('VERIFIED')) return 'ok';
		if (c.startsWith('CORROBORATED')) return 'mid';
		if (c.startsWith('UNKNOWN')) return 'bad';
		return 'mid';
	}
</script>

<div class="panel">
	<h2>HARDWARE FACTS <span class="dim">from research/hardware + the factory parameter block</span></h2>
	<table>
		<thead>
			<tr><th>key</th><th>value</th><th>confidence</th></tr>
		</thead>
		<tbody>
			{#each facts as f (f.key)}
				<tr>
					<td class="k">{f.key}</td>
					<td class="v">{f.value}</td>
					<td><span class="badge {tone(f.confidence)}">{f.confidence}</span></td>
				</tr>
			{/each}
		</tbody>
	</table>
	<p class="note">
		Rows marked UNKNOWN are not missing work — they are questions the factory image cannot answer
		and that need the physical device. See <code>docs/hardware/HARDWARE-UNKNOWNS.md</code>.
	</p>
</div>

<style>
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
	th {
		text-align: left;
		color: #5d6b7a;
		font-weight: 500;
		font-size: 10px;
		letter-spacing: 0.1em;
		border-bottom: 1px solid #1d2530;
		padding: 4px 8px 4px 0;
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
	.badge.ok {
		border-color: #1f6b43;
		color: #37d67a;
	}
	.badge.mid {
		border-color: #6b5a1f;
		color: #d6b237;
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
	code {
		color: #8fa0b0;
	}
</style>
