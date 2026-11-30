<script lang="ts">
	import { api, type MilestoneInfo } from './api';

	let milestones = $state<MilestoneInfo[]>([]);
	let reached = $state(11);

	$effect(() => {
		api.readBootMilestones().then((m) => (milestones = m));
	});
</script>

<div class="grid">
	<div class="panel">
		<h2>BOOT MILESTONE PROTOCOL</h2>
		<ol>
			{#each milestones as m (m.index)}
				<li class:done={m.index <= reached} class:pending={m.index > reached}>
					<span class="idx">[{String(m.index).padStart(2, '0')}]</span>
					<span class="name">{m.name}</span>
					<span class="state">{m.index <= reached ? 'REACHED' : 'NOT RUN'}</span>
				</li>
			{/each}
		</ol>
	</div>

	<div class="panel">
		<h2>RULES</h2>
		<ul class="rules">
			<li>
				A milestone is emitted <b>before</b> anything it depends on exists. The log therefore
				never allocates, never touches a file system and never draws.
			</li>
			<li>
				The sequence is fixed at compile time, so a missing milestone is unambiguous.
			</li>
			<li>
				Out-of-order emission is <b>reported</b> rather than silently accepted — the recorder
				returns whether the milestone was in order.
			</li>
			<li>
				The sink is a fixed-size buffer (<code>CollectingSink</code>), so the boot log works
				before a heap exists.
			</li>
			<li>
				On real hardware the console is <code>ttyS1, 115200 8N1</code> — the factory kernel's
				own command line.
			</li>
		</ul>
		<p class="note">
			These milestones are emitted by the firmware. The companion renders them from the same
			<code>texet-diagnostics</code> crate the kernel uses, so the list cannot drift.
		</p>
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
	h2 {
		font-size: 10px;
		letter-spacing: 0.16em;
		color: #6d7c8c;
		margin: 0 0 8px;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		display: flex;
		gap: 10px;
		padding: 4px 0;
		border-bottom: 1px dotted #151c25;
		font-size: 11px;
	}
	.idx {
		color: #44505e;
	}
	.name {
		flex: 1;
		color: #44505e;
	}
	li.done .name {
		color: #37d67a;
	}
	li.done .idx {
		color: #2a6a48;
	}
	.state {
		font-size: 9px;
		letter-spacing: 0.1em;
		color: #44505e;
	}
	li.done .state {
		color: #37d67a;
	}
	.rules {
		margin: 0;
		padding-left: 16px;
		color: #a9b6c4;
		font-size: 11px;
		line-height: 1.6;
	}
	.rules b {
		color: #c8d2dc;
	}
	code {
		color: #8fa0b0;
	}
	.note {
		margin: 10px 0 0;
		color: #4c5a68;
		font-size: 10px;
		line-height: 1.5;
	}
</style>
