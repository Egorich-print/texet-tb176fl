<script lang="ts">
	import {
		api,
		type DocumentSummary,
		type PageSummary,
		type ReaderStateSummary,
		type SearchMatchSummary,
		type TocEntrySummary,
	} from './api';

	let { path = $bindable(''), format = $bindable('txt') }: { path?: string; format?: string } =
		$props();

	let doc = $state<DocumentSummary | null>(null);
	let pages = $state<PageSummary[]>([]);
	let contents = $state<TocEntrySummary[]>([]);
	let readerState = $state<ReaderStateSummary | null>(null);
	let page = $state(0);
	let error = $state<string>('');

	// The search. It is character-exact and Cyrillic-aware, so it finds
	// "память" in a Russian book — and it was finished, tested and reachable
	// from nowhere until now.
	let needle = $state('');
	let matches = $state<SearchMatchSummary[]>([]);
	let searchSeq = 0;
	let loadSeq = 0;

	$effect(() => {
		const p = path;
		const f = format;
		const q = needle.trim();
		const mine = ++searchSeq;
		if (!p || !q) {
			matches = [];
			return;
		}
		api.searchDocument(p, f, q)
			.then((m) => {
				if (mine === searchSeq) matches = m;
			})
			.catch((e) => {
				if (mine === searchSeq) error = `Search failed: ${String(e)}`;
			});
	});

	$effect(() => {
		const p = path;
		const f = format;
		if (!p) return;
		const mine = ++loadSeq;
		error = '';
		doc = null;
		Promise.all([
			api.loadDocument(p, f),
			api.paginate(p, f, 600, 800),
			api.contents(p, f, 600, 800),
			api.readerState(p),
		])
			.then(([d, ps, toc, rs]) => {
				if (mine !== loadSeq) return;
				doc = d;
				pages = ps;
				contents = toc;
				readerState = rs;
				page = Math.min(page, Math.max(0, ps.length - 1));
			})
			.catch((e) => {
				if (mine === loadSeq) error = String(e);
			});
	});

	let current = $derived(pages[page] ?? null);
</script>

<div class="grid">
	<div class="panel">
		<h2>DOCUMENTIR</h2>
		{#if error}
			<p class="err">{error}</p>
		{:else if doc}
			<div class="meta">
				<span class="k">title</span><span>{doc.title || '(untitled)'}</span>
				<span class="k">blocks</span><span>{doc.block_count}</span>
				<span class="k">chars</span><span>{doc.char_count.toLocaleString()}</span>
				<span class="k">lang</span><span>{doc.language ?? '—'}</span>
			</div>
			{#if readerState}
				<h3 class="toc-title">READING STATE</h3>
				<div class="meta">
					<span class="k">page</span><span>{readerState.page + 1}</span>
					<span class="k">bookmarks</span><span>{readerState.bookmarks.length}</span>
					<span class="k">recent</span><span>{readerState.history.length}</span>
				</div>
				<ul class="toc">
					{#each readerState.bookmarks as b, i (i)}
						<li>
							<span class="lvl">p{b.page + 1}</span>
							<span class="text">{b.label}</span>
						</li>
					{/each}
				</ul>
			{/if}
			{#if contents.length}
				<h3 class="toc-title">CONTENTS</h3>
				<ul class="toc">
					{#each contents as entry, i (i)}
						<li style="padding-left: {(entry.level - 1) * 14}px">
							<span class="lvl">L{entry.level}</span>
							<span class="text">{entry.text}</span>
							<span class="pg">{entry.page === null ? '?' : entry.page + 1}</span>
						</li>
					{/each}
				</ul>
			{/if}
			<h3 class="toc-title">SEARCH</h3>
			<input
				class="searchbox"
				type="search"
				placeholder="find in the document…"
				bind:value={needle}
			/>
			{#if needle.trim()}
				<div class="meta">
					<span class="k">matches</span><span>{matches.length}</span>
				</div>
				<ul class="toc">
					{#each matches as m, i (i)}
						<li>
							<span class="lvl">b{m.block}</span>
							<span class="text">{m.text}</span>
							<span class="pg">+{m.offset}</span>
						</li>
					{/each}
				</ul>
			{/if}
			<ul class="blocks">
				{#each doc.blocks as b, i (i)}
					<li>
						<span class="kind">{b.kind}</span>
						<span class="text">{b.text.slice(0, 120)}{b.text.length > 120 ? '…' : ''}</span>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="dim">loading…</p>
		{/if}
	</div>

	<div class="panel">
		<h2>PAGINATION</h2>
		<div class="pager">
			<button disabled={page === 0} onclick={() => (page = Math.max(0, page - 1))}>◀ PREV</button>
			<span>{pages.length ? `${page + 1} / ${pages.length}` : '—'}</span>
			<button disabled={pages.length === 0 || page + 1 >= pages.length} onclick={() => (page = page + 1)}>NEXT ▶</button>
		</div>
		{#if current}
			<!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrollable document must be keyboard-focusable) -->
			<div class="page-scroll" role="document" tabindex="0" aria-label="Paginated document; scroll to inspect the whole page">
				<div class="pagebox">
					{#each current.lines as l, i (i)}
						<div class="line" style={`top:${l.y}px;height:${l.height}px`}>
							{l.text}
						</div>
					{/each}
				</div>
			</div>
			<p class="dim">
				{current.line_count} lines · layout box is 600×800 CSS px · lines are positioned by the
				paginator, glyphs are drawn by the shared rasteriser
			</p>
		{:else}
			<p class="dim">no pages</p>
		{/if}
	</div>
</div>

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 16px;
		align-items: start;
	}
	@media (max-width: 1000px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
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
	.meta {
		display: grid;
		grid-template-columns: 60px 1fr;
		gap: 2px 8px;
		font-size: 11px;
		margin-bottom: 10px;
	}
	.k {
		color: #5d6b7a;
	}
	.toc-title {
		margin: 18px 0 6px;
		font-size: 11px;
		letter-spacing: 0.14em;
		color: #7fa8c0;
	}
	.searchbox {
		width: 100%;
		box-sizing: border-box;
		background: #101820;
		border: 1px solid #24303c;
		color: #d7e3ec;
		font-family: inherit;
		font-size: 12px;
		padding: 4px 8px;
		margin-bottom: 6px;
	}
	.searchbox:focus {
		outline: none;
		border-color: #3d5a6b;
	}
	.toc {
		list-style: none;
		margin: 0;
		padding: 0;
		border: 1px solid #24303c;
	}
	.toc li {
		display: flex;
		gap: 8px;
		align-items: baseline;
		padding: 3px 8px;
		font-size: 12px;
		border-bottom: 1px solid #1a232c;
	}
	.toc li:last-child {
		border-bottom: 0;
	}
	.toc .lvl {
		color: #3d5a6b;
		font-size: 10px;
		min-width: 22px;
	}
	.toc .text {
		flex: 1;
		color: #c8d4de;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.toc .pg {
		color: #c58b3a;
		font-size: 11px;
	}
	.blocks {
		list-style: none;
		margin: 0;
		padding: 0;
		max-height: 460px;
		overflow: auto;
	}
	.blocks li {
		display: flex;
		gap: 8px;
		padding: 3px 0;
		border-bottom: 1px dotted #151c25;
	}
	.kind {
		flex: 0 0 76px;
		color: #37d67a;
		font-size: 10px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}
	.text {
		color: #a9b6c4;
		white-space: pre-wrap;
	}
	.pager {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 8px;
	}
	.pager button {
		background: #11161d;
		border: 1px solid #223040;
		color: #7d8c9c;
		padding: 4px 10px;
		font-size: 10px;
	}
	.pager span {
		color: #c8d2dc;
	}
	.page-scroll {
		max-width: 100%;
		max-height: 70vh;
		overflow: auto;
		border: 1px solid #2a3644;
	}
	.page-scroll:focus-visible {
		outline: 2px solid #c58b3a;
		outline-offset: 2px;
	}
	.pagebox {
		position: relative;
		width: 600px;
		height: 800px;
		overflow: hidden;
		background: #fff;
		color: #000;
		font-family: ui-monospace, Menlo, monospace;
		font-size: 10px;
	}
	.line {
		position: absolute;
		left: 8px;
		right: 8px;
		white-space: pre-wrap;
	}
	.dim {
		color: #44505e;
		font-size: 10px;
	}
	.err {
		color: #e07a6a;
	}
</style>
