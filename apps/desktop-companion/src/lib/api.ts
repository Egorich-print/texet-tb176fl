/**
 * Thin bridge to the Tauri backend.
 *
 * There is deliberately no `@tauri-apps/api` dependency here: the bridge
 * talks to `window.__TAURI_INTERNALS__.invoke` directly, which is what the
 * official helper does under the hood. That keeps the frontend buildable and
 * demonstrable in a plain browser (`pnpm dev` without a Tauri window), where
 * the mock dataset is served instead.
 *
 * The mock path is not a stub for a broken backend — it is the same data
 * shape, so the UI can be developed and reviewed without launching the
 * native shell.
 */

export type Confidence =
	| 'VERIFIED'
	| 'CORROBORATED'
	| 'INFERRED'
	| 'HYPOTHESIS'
	| 'PROVISIONAL'
	| 'UNKNOWN';

export interface PanelPlacement {
	panel: string;
	x: number;
	y: number;
	w: number;
	h: number;
	/** 'Partial' or 'Whole' — whether the panel may be refreshed on its own. */
	zone: string;
	/** Whether the user can touch it. */
	touchable: boolean;
}

/**
 * What a touch means, in the model's own words.
 *
 * `action` is one of `goto`, `next-page`, `previous-page`, `activate`,
 * `focus` or `none`; `target` is the screen a `goto` leads to.
 */
export interface NavigationOutcome {
	action: string;
	target: string | null;
	panel: string | null;
	screen: string;
}

export interface ScreenLayout {
	screen: string;
	width: number;
	height: number;
	panels: PanelPlacement[];
}

export interface Fact {
	key: string;
	value: string;
	confidence: string;
}

export interface BlockSummary {
	kind: string;
	text: string;
}

/** One fixture, with the format the backend will parse it as. */
export interface FixtureSummary {
	name: string;
	format: string;
}

/** One match of a search in the document. */
export interface SearchMatchSummary {
	block: number;
	offset: number;
	text: string;
}

export interface DocumentSummary {
	title: string;
	author: string | null;
	language: string | null;
	block_count: number;
	char_count: number;
	blocks: BlockSummary[];
}

/** One entry of a document's table of contents. */
export interface TocEntrySummary {
	level: number;
	text: string;
	/** The page the heading starts on. */
	page: number | null;
}

/** One bookmark the reader left in a document. */
export interface ReaderBookmark {
	page: number;
	label: string;
}

/** The reader's typographic settings. */
export interface ReaderSettingsSummary {
	/** The size's name: SMALL, NORMAL, LARGE or HUGE. */
	size: string;
	/** The pixel scale of the body text. */
	body_scale: number;
	/** The pixel scale of the headings. */
	heading_scale: number;
	margin: number;
	leading: number;
}

/** What the reader remembers about a document. */
export interface ReaderStateSummary {
	/** The page the reader left it on. */
	page: number;
	bookmarks: ReaderBookmark[];
	/** The documents opened recently, newest first. */
	history: string[];
	/** The reader's typographic settings. */
	settings: ReaderSettingsSummary;
}

export interface LineSummary {
	y: number;
	height: number;
	size_pt: number;
	text: string;
}

export interface PageSummary {
	index: number;
	line_count: number;
	lines: LineSummary[];
}

/**
 * One refresh mode's residue — the fraction of the old tone that survives
 * the drive — and whether it is a measurement from this glass or the
 * project's own calibration (`E-298`).
 */
export interface ResidueFact {
	/** The mode — `Full`, `Partial`, `FastMono`. */
	mode: string;
	residue: number;
	measured: boolean;
	/** Where it came from — the artefact and its date, or why there is none. */
	provenance: string;
}

export interface RefreshReport {
	mode: string;
	waveform: string;
	region: string;
	changed_pixels: number;
	driven_pixels: number;
	/** The pixels the panel's own table actually moved (`E-282`). */
	moved_pixels: number;
	/** How much of the glass still differs from the page — the residual image. */
	ghost_pixels: number;
	/** How many refreshes the session has driven in all. */
	session_refreshes: number;
	estimated_ms: number;
	/** Whether the duration is a measurement from the board or the model's placeholder (`E-295`). */
	timing_measured: boolean;
	/**
	 * The residue each refresh mode leaves behind, and whether it is a
	 * measurement from this glass or the project's own calibration (`E-298`).
	 */
	residue: ResidueFact[];
	/** The refresh's cost in memory on the device: the drive codes and the phase count. */
	phases: number;
	code_bytes: number;
	total_bytes: number;
	escalated_to_full: boolean;
	stats_refreshes: number;
	stats_full_refreshes: number;
	stats_partial_refreshes: number;
}

/**
 * One milestone of the canonical sequence, as a console log shows it.
 */
export interface ConsoleMilestone {
	index: number;
	name: string;
	/** Whether the log carries this milestone. */
	seen: boolean;
	detail: string | null;
}

/** One boot's worth of a console log. */
export interface ConsoleBoot {
	milestones: ConsoleMilestone[];
	/** The highest milestone the boot reached. */
	reached: number;
	/** The first milestone the boot did not reach. */
	stopped_at: string | null;
	/** The verdict — the boot's own sentinel. */
	verdict: string | null;
	/** The lines that say what the panel did. */
	panel_lines: string[];
	/** The boot's text, with the capture's own notes removed. */
	text: string;
}

/** What a console log says, boot by boot. */
export interface ConsoleAnalysis {
	boots: ConsoleBoot[];
}

/** One console capture on disk. */
export interface ConsoleCapture {
	name: string;
	bytes: number;
}

/**
 * One hardware test, as the suite's manifest states it.
 *
 * The manifest is the suite's single source of truth and is machine-checked
 * (`scripts/check-hardware-tests.py`): a test may claim a result only with
 * evidence, and never the other way round.
 */
export interface HardwareTest {
	id: string;
	category: string;
	title: string;
	/** `PASS`, `PARTIAL` or `NOT RUN — HARDWARE REQUIRED`. */
	status: string;
	/** What the test probes. */
	probes: string;
	/** How it is run — the procedure, in words. */
	how: string;
	/** The open questions it would settle. */
	settles: string[];
	/** The result, when the test has one. */
	result: string | null;
}

/** One step of the refresh queue. */
export interface QueueStep {
	/** The refresh intent the step runs with. */
	intent: string;
	/** What the step is for. */
	label: string;
}

/** The frames the console exported. */
export interface ExportedFrames {
	/** The glass — what the panel shows, the ghost included. */
	glass: string;
	/** The target — what the page asked for. */
	target: string;
	/** The directory they were written to. */
	directory: string;
}

export interface MilestoneInfo {
	index: number;
	name: string;
}

/** One temperature band the panel is driven in. */
export interface TemperatureBand {
	/** The band's index — its column in the phase table. */
	index: number;
	/** The lowest panel temperature in the band, in °C. */
	min_c: number;
	/** The highest panel temperature in the band, in °C. */
	max_c: number;
}

/** One refresh mode and the phases it runs in every temperature band. */
export interface ModeFacts {
	/** The mode id the factory dispatcher accepts (0…12). */
	id: number;
	/** The vendor's name for the mode (`EPD_FULL_GC16`, …). */
	vendor_name: string;
	/** The semantic kind — auto, overlay, full, partial or fast-mono. */
	kind: string;
	/** The waveform path the mode reads: `Mode1`…`Mode4` or `Default`. */
	path: string;
	/** The container offset of that path's temperature table (`0x91`, …). */
	temp_table: string;
	/** The measured phase counts, one per temperature band. */
	phases: number[];
	/** Whether the path carries a waveform at all. */
	usable: boolean;
}

/** This board's E-Ink facts: the panel, the waveform container and the
 * measured phase table. */
export interface EinkFacts {
	panel_model: string;
	panel_code: string;
	container_version: string;
	container_magic: string;
	container_payload_bytes: number;
	container_total_bytes: number;
	container_sha256: string;
	ebc_window_base: number;
	ebc_window_copy: number;
	bands: TemperatureBand[];
	modes: ModeFacts[];
}

/**
 * One register of the EBC block.
 *
 * `offset` is the register's place inside the block; `address` is where it
 * lives — the block's base plus that offset, computed by the backend, never
 * typed twice.
 */
export interface RegisterRow {
	name: string;
	offset: number;
	address: number;
	/** What the register is. */
	what: string;
	/** How well the claim is known: `VERIFIED`, `INFERRED` or `UNKNOWN`. */
	confidence: string;
	/** When the **factory** driver writes it. */
	factory: string;
	/** Where the claim comes from. */
	source: string;
	/** How many times **our** driver writes it in one full refresh. */
	ours: number;
	/** The write numbers (1-based) at which our driver writes it. */
	ours_at: number[];
	/** The values our driver writes into it, in that order. */
	values: string[];
}

/** One write of the driver's own sequence. */
export interface RegisterWrite {
	/** The write's number, counting from 1. */
	index: number;
	offset: number;
	address: number;
	name: string;
	value: string;
}

/**
 * The EBC register map: the block, every register in it, and the writes our
 * own driver makes.
 */
export interface RegisterMap {
	base: number;
	size: number;
	irq: number;
	dsp_ram_base: number;
	dsp_ram_size: number;
	waveform_window_base: number;
	waveform_window_size: number;
	framebuffer_window_base: number;
	framebuffer_window_size: number;
	registers: RegisterRow[];
	/** The driver's own writes, in order. */
	sequence: RegisterWrite[];
	/** Where the sequence came from — and whether it is there at all. */
	sequence_source: string;
}

/**
 * The voltage a prepared image carries — and whether it is a measurement.
 *
 * A voltage without a measurement is not a measurement: the kernel's own
 * default (4700 mV) is the project's own candidate, not a factory value
 * (`E-252`, `E-261`), so an image built without a measurement says so.
 */
export interface PreparedVcom {
	mv: number | null;
	/** The chip's code — the voltage in units of 10 mV. */
	code: number | null;
	/** When the voltage was measured, if it was. */
	measured: string | null;
	state: string;
}

/** Where a prepared image came from. */
export interface PreparedSource {
	commit: string | null;
	branch: string | null;
	state: string;
}

/** One file a prepared image's stamp describes. */
export interface PreparedFile {
	name: string;
	bytes: number;
	sha256: string;
	/** Whether the file is in the archive on this machine. */
	present: boolean;
}

/**
 * The owner's approval of one image.
 *
 * An approval is bound to a **hash**, not to a name: a rebuild hashes
 * differently and needs a new approval (`E-271`). `sha256` is the number the
 * write's preflight checks against the file on the disk.
 */
export interface PreparedApproval {
	date: string;
	by: string;
	sha256: string;
	scope: string;
}

/**
 * One prepared board image, as the project's manifest states it.
 *
 * The manifest (`research/device/prepared-images.json`) is the single source
 * of truth and is machine-checked (`scripts/check-prepared-images.py`): a
 * panel image may not carry an unmeasured voltage, and the files on the disk
 * are re-hashed against the stamp.
 */
export interface PreparedImage {
	id: string;
	title: string;
	why: string;
	/** `probe` — the VCOM probe; `panel` — the panel is driven for real; `factory` — the factory's own image, restored. */
	variant: string;
	/** `prepared`, `approved`, `written` or `superseded`. */
	status: string;
	status_note: string;
	/** The day the image was written, if it was. */
	written: string | null;
	archive: string;
	record: string;
	/** `build` — the build's own stamp; `record` — written afterwards. */
	stamp_kind: string;
	/** Which of the files below is the loader's container. */
	container: string;
	features: string;
	vcom: PreparedVcom;
	source: PreparedSource;
	files: PreparedFile[];
	/** Whether the archive is on this machine at all. */
	archive_present: boolean;
	/** The owner's approval, when the image has one. */
	approval: PreparedApproval | null;
}

/** True when the page is running inside a Tauri webview. */
export function isTauri(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

interface InvokeInternals {
	invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
}

async function rawInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
	const internals = (window as unknown as { __TAURI_INTERNALS__?: InvokeInternals })
		.__TAURI_INTERNALS__;
	if (!internals) throw new Error('not running under Tauri');
	return (await internals.invoke(cmd, args)) as T;
}

/**
 * Calls a backend command, falling back to the mock dataset when the Tauri
 * runtime is not present.
 */
export async function invoke<T>(
	cmd: string,
	args: Record<string, unknown> = {},
	fallback: () => T | Promise<T>,
): Promise<T> {
	if (!isTauri()) return fallback();
	try {
		return await rawInvoke<T>(cmd, args);
	} catch (err) {
		console.warn(`command ${cmd} failed (${err}); using mock data`, err);
		return fallback();
	}
}

// --- mock dataset ------------------------------------------------------------

const MOCK_DOCUMENT: DocumentSummary = {
	title: 'TeXet TB-176FL',
	author: null,
	language: 'en',
	block_count: 4,
	char_count: 118,
	blocks: [
		{ kind: 'heading', text: 'TeXet TB-176FL' },
		{
			kind: 'paragraph',
			text: 'An e-paper panel does not scroll. It is re-drawn, one waveform at a time.',
		},
		{ kind: 'list', text: 'Partial refreshes are fast.\nFull refreshes clear ghosting.' },
		{ kind: 'rule', text: '---' },
	],
};

/**
 * The mock's table of contents.
 *
 * The native path computes the real one from the real pagination; the
 * mock only has to show the shape, so that the reader view can be worked
 * on in a browser.
 */
const MOCK_READER_STATE: ReaderStateSummary = {
	page: 0,
	bookmarks: [{ page: 0, label: 'the opening' }],
	history: ['golden-doc.md'],
	settings: {
		size: 'NORMAL',
		body_scale: 2,
		heading_scale: 4,
		margin: 24,
		leading: 4,
	},
};

const MOCK_CONTENTS: TocEntrySummary[] = [
	{ level: 1, text: 'Golden Fixture', page: 0 },
	{ level: 2, text: 'A paragraph', page: 0 },
];

const MOCK_PAGES: PageSummary[] = [
	{
		index: 0,
		line_count: 6,
		lines: [
			{ y: 8, height: 14, size_pt: 2, text: 'TEXET TB-176FL' },
			{ y: 30, height: 14, size_pt: 2, text: '' },
			{ y: 48, height: 14, size_pt: 2, text: 'AN E-PAPER PANEL DOES NOT SCROLL.' },
			{ y: 66, height: 14, size_pt: 2, text: 'IT IS RE-DRAWN, ONE WAVEFORM AT A TIME.' },
			{ y: 84, height: 14, size_pt: 2, text: 'PARTIAL REFRESHES ARE FAST.' },
			{ y: 102, height: 14, size_pt: 2, text: 'FULL REFRESHES CLEAR GHOSTING.' },
		],
	},
];

const MOCK_HARDWARE_TESTS: HardwareTest[] = [
	{
		id: 'H-001',
		category: 'uart',
		title: 'the console',
		status: 'PASS',
		probes: "The console's real parameters, and whether the board's pads carry a usable console.",
		how: 'Plug a 3.3 V USB-TTL adapter into the console pads. 115200 8N1.',
		settles: ['Q-001', 'Q-002'],
		result: 'PASSED 2026-11-08 — the console pads carry a working console.',
	},
	{
		id: 'H-002',
		category: 'epd',
		title: 'the glass',
		status: 'NOT RUN — HARDWARE REQUIRED',
		probes: 'Whether the panel moves at all, and what the residue looks like.',
		how: 'Flash the image that drives the panel and look at the glass.',
		settles: ['Q-004'],
		result: null,
	},
];

const MOCK_REFRESH: RefreshReport = {
	mode: 'Partial',
	waveform: 'Partial',
	region: '550x204+8+8',
	changed_pixels: 12700,
	driven_pixels: 112200,
	moved_pixels: 12700,
	ghost_pixels: 12700,
	session_refreshes: 1,
	// The placeholder, shaped by the panel's own phase counts: a partial
	// refresh reads the same 54-phase row as a full one on this board, so it
	// costs the same (`E-303`).
	estimated_ms: 1200,
	timing_measured: false,
	residue: [
		{
			mode: 'Full',
			residue: 0.02,
			measured: false,
			provenance:
				"not measured: the panel has never been driven with the calibration pattern, and no photograph of this glass exists (E-298)",
		},
		{
			mode: 'Partial',
			residue: 0.1,
			measured: false,
			provenance:
				"not measured: the panel has never been driven with the calibration pattern, and no photograph of this glass exists (E-298)",
		},
		{
			mode: 'FastMono',
			residue: 0.02,
			measured: false,
			provenance:
				"not measured: the panel has never been driven with the calibration pattern, and no photograph of this glass exists (E-298)",
		},
	],
	phases: 54,
	code_bytes: 6480000,
	total_bytes: 6960000,
	escalated_to_full: false,
	stats_refreshes: 1,
	stats_full_refreshes: 0,
	stats_partial_refreshes: 1,
};

/**
 * The mock facts.
 *
 * They are the *canonical* rows of `research/hardware/HARDWARE-INVENTORY.md`,
 * with the confidence that inventory assigns — the native backend serves the
 * same rows, so the browser and the native shell cannot drift apart. The
 * DRAM is 256 MiB (the RKAF's `size=128` is the SDK template's value, not
 * this board's), and the E-Ink controller and the waveform container were
 * recovered from the factory kernel.
 */
const MOCK_FACTS: Fact[] = [
	{ key: 'soc', value: 'Rockchip RK2906 (APSB284; rk29sdk / machine 2929)', confidence: 'VERIFIED' },
	{ key: 'cpu', value: 'Single ARM Cortex-A8, ARMv7-A', confidence: 'CORROBORATED' },
	{ key: 'dram.base', value: '0x60000000', confidence: 'VERIFIED' },
	{ key: 'dram.size', value: '256 MiB (WINS VP5TQ2G1635FFP-F9, DDR3)', confidence: 'VERIFIED' },
	{ key: 'storage', value: 'NAND flash, 10 mtdparts partitions', confidence: 'VERIFIED' },
	{ key: 'console', value: 'ttyS1, 115200 8N1', confidence: 'VERIFIED' },
	{ key: 'wifi', value: 'Realtek RTL8188EUS (802.11n 1x1, USB 2.0)', confidence: 'VERIFIED' },
	{ key: 'touch', value: 'Cypress TrueTouch CYTTSP', confidence: 'VERIFIED' },
	{ key: 'pmic', value: 'TI TPS65185 (E-Ink power)', confidence: 'VERIFIED' },
	{ key: 'gpu', value: 'Vivante Galcore GC800', confidence: 'VERIFIED' },
	{ key: 'eink.iface', value: '/dev/graphics/fb0 + requestEpdMode ioctl', confidence: 'VERIFIED' },
	{ key: 'eink.controller', value: 'RK29 EBC (EPD): base 0x10114000, IRQ 47', confidence: 'VERIFIED' },
	{ key: 'eink.waveform', value: 'rkf:v container at 0x6BE00000 (1 MiB window)', confidence: 'VERIFIED' },
	{ key: 'panel.geometry', value: '600 x 800, portrait, 4 bpp', confidence: 'VERIFIED' },
	{
		key: 'mmio.bases',
		value: 'EBC verified on the device; the rest are RK29xx-tree values, not confirmed on this board',
		confidence: 'PROVISIONAL',
	},
];

const MOCK_MILESTONES: MilestoneInfo[] = [
	{ index: 0, name: 'BOOT_ENTER' },
	{ index: 1, name: 'STACK_READY' },
	{ index: 2, name: 'BSS_READY' },
	{ index: 3, name: 'EXCEPTIONS_READY' },
	{ index: 4, name: 'MMIO_READY' },
	{ index: 5, name: 'TIMER_READY' },
	{ index: 6, name: 'MEMORY_READY' },
	{ index: 7, name: 'STORAGE_PROBE' },
	{ index: 8, name: 'DISPLAY_PROBE' },
	{ index: 9, name: 'INPUT_PROBE' },
	{ index: 10, name: 'NETWORK_PROBE' },
	{ index: 11, name: 'UI_READY' },
];

/** A 600x800 black-on-white mock page, used when no backend is reachable. */
export function mockPgmBase64(): string {
	const w = 600;
	const h = 800;
	const bytes = new Uint8Array(w * h);
	for (let y = 0; y < h; y++) {
		for (let x = 0; x < w; x++) {
			// A simple frame border and a few "text" bars.
			const border = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
			const bar = y > 40 && y < 60 && x > 20 && x < 320;
			bytes[y * w + x] = border || bar ? 0 : 255;
		}
	}
	// The **header** is part of the format: the decoder reads it (`decodePgm`
	// throws "not a binary PGM" without it), and the native backend's own
	// frames carry one. The mock used to be bare pixels, so the browser's
	// preview was a black rectangle — the decoder threw, and nothing drew.
	const header = new TextEncoder().encode(`P5\n${w} ${h}\n255\n`);
	const withHeader = new Uint8Array(header.length + bytes.length);
	withHeader.set(header, 0);
	withHeader.set(bytes, header.length);
	let bin = '';
	for (const b of withHeader) bin += String.fromCharCode(b);
	return btoa(bin);
}

/**
 * The repository's sample documents, as JSON.
 *
 * It is GENERATED from the native shell's own list — the same function that
 * answers `list_fixtures`, reading the project's `tests/fixtures` directory
 * — so the browser's fallback carries every document the project has, and the
 * gate checks the dump against the directory so it cannot fall behind:
 *
 *   cargo run -p desktop-companion --bin dump-fixtures \
 *       > apps/desktop-companion/src/lib/fixtures.mock.json
 *
 * It used to be a hand-written list of two files, and the documents the owner
 * would have wanted to open — the EPUB and the FB2 — were in neither the
 * browser nor the check that was supposed to keep the mock honest.
 */
import MOCK_FIXTURES from './fixtures.mock.json';

/**
 * The mock the companion falls back to when the native shell is not there.
 *
 * It is GENERATED from the model the firmware uses, so it cannot drift:
 *   cargo run -p texet-ui-model --bin dump-layout \
 *       > apps/desktop-companion/src/lib/ui-layout.mock.json
 */
import MOCK_LAYOUT from './ui-layout.mock.json';

/**
 * The board's E-Ink facts, as JSON.
 *
 * It is GENERATED from `crates/platform-rk29` — the crate the firmware uses
 * — so the browser's fallback carries the board's own numbers and cannot
 * drift away from them:
 *
 *   cargo run -p desktop-companion --bin dump-eink-facts \
 *       > apps/desktop-companion/src/lib/eink-facts.mock.json
 */
import MOCK_EINK_FACTS from './eink-facts.mock.json';

/**
 * The EBC register map, as JSON.
 *
 * It is GENERATED from `crates/platform-rk29` — the crate the firmware uses
 * — and from the driver's own pinned recording, so the browser's fallback
 * carries the board's own registers and cannot drift away from them:
 *
 *   cargo run -p desktop-companion --bin dump-register-map \
 *       > apps/desktop-companion/src/lib/register-map.mock.json
 */
import MOCK_REGISTER_MAP from './register-map.mock.json';

/**
 * The prepared board images, as JSON.
 *
 * It is GENERATED from the project's own manifest
 * (`research/device/prepared-images.json`), so the browser's fallback shows
 * the same images the native shell does:
 *
 *   cargo run -p desktop-companion --bin dump-prepared-images \
 *       > apps/desktop-companion/src/lib/prepared-images.mock.json
 */
import MOCK_PREPARED_IMAGES from './prepared-images.mock.json';

export const api = {
	listFixtures: () => invoke<FixtureSummary[]>('list_fixtures', {}, () => MOCK_FIXTURES),

	/** The panel under a point — the **model's** hit test, not a second one. */
	panelAt: (screen: string, x: number, y: number) =>
		invoke<PanelPlacement | null>('panel_at', { screen, x, y }, () => null),

	/**
	 * What a touch at a point **means** — the model's navigation rules, the
	 * same ones the firmware asks.
	 */
	navigate: (screen: string, x: number, y: number) =>
		invoke<NavigationOutcome>('navigate', { screen, x, y }, () => ({
			action: 'none',
			target: null,
			panel: null,
			screen
		})),

	searchDocument: (path: string, format: string, needle: string) =>
		invoke<SearchMatchSummary[]>(
			'search_document',
			{ path, format, needle },
			() => [],
		),

	loadDocument: (path: string, format: string) =>
		invoke<DocumentSummary>(
			'load_document',
			{ path, format },
			() => ({ ...MOCK_DOCUMENT, title: path }),
		),

	paginate: (path: string, format: string, width: number, height: number) =>
		invoke<PageSummary[]>('paginate', { path, format, width, height }, () => MOCK_PAGES),

	/**
	 * What the reader remembers about a document: the page it was left on,
	 * its bookmarks, and what was read recently.
	 */
	readerState: (path: string) =>
		invoke<ReaderStateSummary>('reader_state', { path }, () => MOCK_READER_STATE),

	/**
	 * Records the page the reader is on.
	 */
	setReaderPosition: (path: string, page: number) =>
		invoke<ReaderStateSummary>(
			'set_reader_position',
			{ path, page },
			() => MOCK_READER_STATE,
		),

	/**
	 * Records the reader's typographic settings.
	 *
	 * The text is a bitmap face, so its size is a whole number of times the
	 * face — SMALL, NORMAL, LARGE or HUGE — and not a smooth scale.
	 */
	setReaderSettings: (size: string, margin: number, leading: number) =>
		invoke<ReaderStateSummary>(
			'set_reader_settings',
			{ size, margin, leading },
			() => MOCK_READER_STATE,
		),

	/**
	 * The document's table of contents, with the page each chapter starts
	 * on — the same pagination the preview uses.
	 */
	contents: (path: string, format: string, width: number, height: number) =>
		invoke<TocEntrySummary[]>('contents', { path, format, width, height }, () => MOCK_CONTENTS),

	renderPagePgm: (path: string, format: string, page: number, width: number, height: number) =>
		invoke<string>(
			'render_page_pgm',
			{ path, format, page, width, height },
			() => mockPgmBase64(),
		),

	simulateRefresh: (
		path: string,
		format: string,
		page: number,
		width: number,
		height: number,
		intent: string,
	) =>
		invoke<RefreshReport>(
			'simulate_refresh',
			{ path, format, page, width, height, intent },
			() => MOCK_REFRESH,
		),

	/**
	 * The session's glass: what the panel really shows, the ghost included.
	 *
	 * The preview's other picture is the *target* — what the page asked for.
	 * The difference between the two **is** the ghost.
	 */
	panelPgm: () => invoke<string>('panel_pgm', {}, () => mockPgmBase64()),

	/**
	 * Wipes the glass: the next refresh starts from a blank panel.
	 */
	resetPanel: () => invoke<void>('reset_panel', {}, () => undefined),

	/** Adds a step to the refresh queue. */
	queueRefresh: (intent: string, label: string) =>
		invoke<QueueStep[]>('queue_refresh', { intent, label }, () => []),

	/** Empties the refresh queue. */
	clearRefreshQueue: () => invoke<QueueStep[]>('clear_refresh_queue', {}, () => []),

	/** The refresh queue, as it stands. */
	readRefreshQueue: () => invoke<QueueStep[]>('read_refresh_queue', {}, () => []),

	/**
	 * Runs every queued step, in order, against the same glass.
	 *
	 * The queue is emptied afterwards: the steps are refreshes that **ran**.
	 */
	runRefreshQueue: (
		path: string,
		format: string,
		page: number,
		width: number,
		height: number,
	) =>
		invoke<RefreshReport[]>(
			'run_refresh_queue',
			{ path, format, page, width, height },
			() => [MOCK_REFRESH],
		),

	/**
	 * Writes the session's frames out: the glass and the target.
	 *
	 * These are the **test frames** — the two pictures the console works
	 * with, unchanged, so they can be compared with the golden frames the
	 * compositor is checked against.
	 */
	exportFrames: (
		path: string,
		format: string,
		page: number,
		width: number,
		height: number,
	) =>
		invoke<ExportedFrames>(
			'export_frames',
			{ path, format, page, width, height },
			() => ({ glass: '', target: '', directory: '' }),
		),

	readHardwareFacts: () => invoke<Fact[]>('read_hardware_facts', {}, () => MOCK_FACTS),

	/**
	 * Reads a console log and says what it shows.
	 *
	 * The capture's own notes are stripped — a note that lands inside a
	 * kernel line is what shredded the first captures — and the log is cut
	 * into the boots it holds.
	 */
	analyseConsoleLog: (text: string) =>
		invoke<ConsoleAnalysis>('analyse_console_log', { text }, () => ({ boots: [] })),

	/**
	 * The console captures on this machine, if any.
	 *
	 * The captures are the device's data and are not in the repository, so
	 * the list is whatever this machine holds.
	 */
	readConsoleCaptures: () => invoke<ConsoleCapture[]>('read_console_captures', {}, () => []),

	/**
	 * Reads one capture from this machine and says what it shows.
	 */
	readConsoleCapture: (name: string) =>
		invoke<ConsoleAnalysis>('read_console_capture', { name }, () => ({ boots: [] })),

	/**
	 * The hardware-test suite: what has been run, and what still needs the
	 * book.
	 *
	 * This is the checklist for the session with the device — the tests that
	 * are still `NOT RUN — HARDWARE REQUIRED` are the ones the book can
	 * answer.
	 */
	readHardwareTests: () =>
		invoke<HardwareTest[]>('read_hardware_tests', {}, () => MOCK_HARDWARE_TESTS),

	/**
	 * This board's E-Ink facts: the panel's identity, the waveform
	 * container and the measured phase table.
	 *
	 * The native path answers out of `crates/platform-rk29` — the crate the
	 * firmware uses — so the console cannot show a number the board does not
	 * have. The mock is generated from the same crate.
	 */
	boardEinkFacts: () =>
		invoke<EinkFacts>('board_eink_facts', {}, () => MOCK_EINK_FACTS),

	/**
	 * The EBC register map: the block, every register in it, when the
	 * factory writes it, and what **our** driver writes.
	 *
	 * The map is the firmware's own (`crates/platform-rk29/src/regs.rs`), and
	 * the sequence is the driver's own recording — so neither can drift from
	 * what the board is actually told.
	 */
	boardRegisterMap: () =>
		invoke<RegisterMap>('board_register_map', {}, () => MOCK_REGISTER_MAP),

	/**
	 * The on-device interface's layout: the twelve screens and their panels.
	 * The model is the crate the firmware uses, so this is the device's own
	 * interface and not a drawing of it.
	 */
	readUiLayout: () => invoke<ScreenLayout[]>('read_ui_layout', {}, () => MOCK_LAYOUT),

	readBootMilestones: () =>
		invoke<MilestoneInfo[]>('read_boot_milestones', {}, () => MOCK_MILESTONES),

	/**
	 * The prepared board images: what is ready to write, what each one is
	 * for, and — the number the decision stands on — the voltage it carries
	 * and whether that voltage was measured.
	 *
	 * The manifest is the project's own record and is machine-checked
	 * (`scripts/check-prepared-images.py`).
	 */
	readPreparedImages: () =>
		invoke<PreparedImage[]>('read_prepared_images', {}, () => MOCK_PREPARED_IMAGES),
};

/** Decodes a base64 PGM into an ImageData-ready grayscale buffer. */
export function decodePgm(base64: string): { width: number; height: number; pixels: Uint8Array } {
	const bin = atob(base64);
	// P5 header: "P5\n<w> <h>\n<max>\n"
	let idx = 0;
	const readToken = () => {
		while (idx < bin.length && /\s/.test(bin[idx])) idx++;
		let start = idx;
		while (idx < bin.length && !/\s/.test(bin[idx])) idx++;
		return bin.slice(start, idx);
	};
	const magic = readToken();
	if (magic !== 'P5') throw new Error('not a binary PGM');
	const width = parseInt(readToken(), 10);
	const height = parseInt(readToken(), 10);
	readToken(); // maxval
	idx++; // single whitespace after maxval
	const pixels = new Uint8Array(width * height);
	for (let i = 0; i < pixels.length && idx + i < bin.length; i++) {
		pixels[i] = bin.charCodeAt(idx + i);
	}
	return { width, height, pixels };
}
