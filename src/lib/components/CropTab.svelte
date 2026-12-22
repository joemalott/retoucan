<script lang="ts">
	import { onMount } from 'svelte';
	import {
		api,
		fileName,
		spread,
		type Config,
		type CropConfig,
		type CropPreview,
		type LightroomState
	} from '$lib/api';
	import { ASPECTS, NO_CROP } from '$lib/options';

	let {
		config,
		save,
		chosen = [],
		lr
	}: {
		config: Config;
		save: (c: Config) => Promise<void>;
		chosen?: string[];
		lr: LightroomState;
	} = $props();

	let crop = $derived<CropConfig>(config.crop ?? NO_CROP);
	let samples = $state<string[]>([]);
	let thumbs = $state<Record<string, string>>({});
	let current = $state<string | null>(null);
	let preview = $state<CropPreview | null>(null);
	let loading = $state(false);
	let error = $state<string | null>(null);
	let view = $state<'frame' | 'result'>('frame');
	let note = $state<string | null>(null);
	const cache = new Map<string, CropPreview>();

	onMount(async () => {
		const source = chosen.length ? chosen : lr.selected.length > 1 ? lr.selected : [];
		if (source.length) {
			samples = spread(source);
		} else {
			try {
				samples = await api.samplePhotos(config.style, 10);
			} catch {
				note = 'Choose photos first to see how they crop.';
			}
		}
		if (samples[0]) current = samples[0];
		for (const s of samples) {
			api.loadPreview(s, 220).then((p) => (thumbs[s] = p.url)).catch(() => {});
		}
	});

	// Re-plan whenever the photo or the crop settings change.
	$effect(() => {
		const path = current;
		const c = { ...crop };
		if (!path) return;
		const key = path + JSON.stringify(c);
		const hit = cache.get(key);
		if (hit) {
			preview = hit;
			return;
		}
		loading = true;
		error = null;
		api.cropPreview(path, c)
			.then((p) => {
				cache.set(key, p);
				if (current === path) preview = p;
			})
			.catch((e) => (error = String(e)))
			.finally(() => (loading = false));
	});

	function set(patch: Partial<CropConfig>) {
		save({ ...config, crop: { ...crop, ...patch } });
	}

	let off = $derived(!crop.straighten && crop.aspect === 'original');

	// The crop box in preview pixels.
	let box = $derived.by(() => {
		if (!preview) return null;
		const { width: W, height: H, plan } = preview;
		return {
			cx: plan.center[0] * W,
			cy: plan.center[1] * H,
			w: plan.size[0] * W,
			h: plan.size[1] * H,
			angle: plan.angle
		};
	});

	let verdict = $derived.by(() => {
		if (!preview) return '';
		const p = preview.plan;
		if (!crop.straighten) return '';
		if (p.angle !== 0) return `Tilted ${Math.abs(p.angle).toFixed(1)}° ${p.angle > 0 ? 'clockwise' : 'counterclockwise'}. Straightened.`;
		if (p.confidence < 0.3) return 'No clear lines to level by. Left as shot.';
		if (Math.abs(p.tilt) > 5) return `Looks tilted ${Math.abs(p.tilt).toFixed(1)}°, probably on purpose. Left as shot.`;
		return 'Already level.';
	});
</script>

<div class="page">
	<section class="viewer">
		<div class="pv">
			{#if preview && box}
				{#if view === 'frame' || off}
					<div class="stage" style="aspect-ratio: {preview.width} / {preview.height}; width: min(100cqw, calc(100cqh * {preview.width / preview.height}))">
						<img src={preview.url} alt="" />
						{#if !off}
							<div
								class="shade"
								style="left: {((box.cx - box.w / 2) / preview.width) * 100}%; top: {((box.cy - box.h / 2) /
									preview.height) *
									100}%; width: {(box.w / preview.width) * 100}%; height: {(box.h / preview.height) *
									100}%; transform: rotate({box.angle}deg)"
							></div>
							<svg viewBox="0 0 {preview.width} {preview.height}" preserveAspectRatio="none">
								<g transform="rotate({box.angle} {box.cx} {box.cy})">
									<rect
										x={box.cx - box.w / 2}
										y={box.cy - box.h / 2}
										width={box.w}
										height={box.h}
										fill="none"
										stroke="var(--beak)"
										stroke-width="2"
										vector-effect="non-scaling-stroke"
									/>
									{#each [1, 2] as i}
										<line
											x1={box.cx - box.w / 2 + (box.w * i) / 3}
											x2={box.cx - box.w / 2 + (box.w * i) / 3}
											y1={box.cy - box.h / 2}
											y2={box.cy + box.h / 2}
											class="third"
										/>
										<line
											y1={box.cy - box.h / 2 + (box.h * i) / 3}
											y2={box.cy - box.h / 2 + (box.h * i) / 3}
											x1={box.cx - box.w / 2}
											x2={box.cx + box.w / 2}
											class="third"
										/>
									{/each}
								</g>
							</svg>
						{/if}
					</div>
				{:else}
					<!-- The finished crop: the photo turned and placed so the box fills the frame. -->
					<div class="stage result" style="aspect-ratio: {box.w} / {box.h}; width: min(100cqw, calc(100cqh * {box.w / box.h}))">
						<img
							src={preview.url}
							alt=""
							style="width: {(preview.width / box.w) * 100}%; transform: rotate({-box.angle}deg) translate({(-box.cx /
								preview.width) *
								100}%, {(-box.cy / preview.height) * 100}%)"
						/>
					</div>
				{/if}
			{:else if error}
				<p class="muted">{error}</p>
			{:else}
				<div class="empty muted">{note ?? 'Loading…'}</div>
			{/if}
			{#if loading}<span class="spinner">Working…</span>{/if}
		</div>
		<div class="strip">
			{#each samples as s}
				<button class="thumb" class:on={s === current} onclick={() => (current = s)} title={fileName(s)}>
					{#if thumbs[s]}<img src={thumbs[s]} alt="" />{/if}
				</button>
			{/each}
		</div>
	</section>

	<section class="side">
		<div class="card controls">
			<h3>Crop & straighten</h3>
			<p class="muted small">
				Retoucan sets Lightroom's own crop, so you can drag it or reset it in the Crop tool afterward.
			</p>

			<button class="toggle" class:on={crop.straighten} onclick={() => set({ straighten: !crop.straighten })}>
				<span>
					<b>Straighten</b>
					<small>Levels horizons, doorways and walls when the lines agree. Leaves the photo alone when they don't.</small>
				</span>
				<span class="switch" class:on={crop.straighten}></span>
			</button>

			<div>
				<div class="label">Shape</div>
				<div class="aspects">
					{#each ASPECTS as a}
						<button class="aspect" class:on={crop.aspect === a.id} onclick={() => set({ aspect: a.id })}>
							<b>{a.label}</b>
							<small>{a.text}</small>
						</button>
					{/each}
				</div>
				<p class="muted small">The long side follows each photo, so 4:5 is tall on verticals and wide on horizontals.</p>
			</div>

			<button
				class="toggle"
				class:on={crop.follow_subject}
				disabled={crop.aspect === 'original'}
				onclick={() => set({ follow_subject: !crop.follow_subject })}
			>
				<span>
					<b>Follow the people</b>
					<small>Slides the crop toward faces and detail instead of the dead center.</small>
				</span>
				<span class="switch" class:on={crop.follow_subject && crop.aspect !== 'original'}></span>
			</button>
		</div>

		{#if !off}
			<div class="seg">
				<button class:on={view === 'frame'} onclick={() => (view = 'frame')}>Show crop box</button>
				<button class:on={view === 'result'} onclick={() => (view = 'result')}>Show result</button>
			</div>
		{/if}
		{#if verdict}<p class="verdict">{verdict}</p>{/if}
		{#if off}<p class="muted small">Crop is off. Photos keep their frame.</p>{/if}
	</section>
</div>

<style>
	.page {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 320px;
		height: 100%;
	}
	.viewer {
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 24px;
		min-height: 0;
	}
	.pv {
		flex: 1;
		min-height: 0;
		display: grid;
		place-items: center;
		position: relative;
		container-type: size;
	}
	.stage {
		position: relative;
		overflow: hidden;
		border-radius: 6px;
	}
	.stage > img {
		width: 100%;
		height: 100%;
		display: block;
		object-fit: contain;
	}
	.stage svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}
	.stage.result > img {
		position: absolute;
		left: 50%;
		top: 50%;
		height: auto;
		max-width: none;
		transform-origin: 0 0;
	}
	/* Darkens everything outside the crop box; the stage clips the shadow. */
	.shade {
		position: absolute;
		box-shadow: 0 0 0 100vmax rgba(0, 0, 0, 0.58);
	}
	.third {
		stroke: rgba(255, 255, 255, 0.35);
		stroke-width: 1;
		vector-effect: non-scaling-stroke;
	}
	.empty {
		padding: 40px;
	}
	.spinner {
		position: absolute;
		top: 8px;
		right: 8px;
		font-size: 12px;
		background: var(--card);
		padding: 3px 8px;
		border-radius: 6px;
	}
	.strip {
		display: flex;
		gap: 8px;
		overflow-x: auto;
		padding-bottom: 4px;
	}
	.thumb {
		flex: none;
		width: 92px;
		height: 62px;
		border-radius: 8px;
		overflow: hidden;
		background: var(--well);
		border: 2px solid transparent;
		padding: 0;
	}
	.thumb.on {
		border-color: var(--beak);
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}
	.side {
		border-left: 1px solid var(--line);
		background: var(--panel);
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 18px;
		min-height: 0;
		overflow-y: auto;
	}
	.controls {
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 16px;
		background: var(--card);
	}
	.toggle {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		text-align: left;
	}
	.toggle:disabled {
		opacity: 0.45;
	}
	.toggle span:first-child {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	small {
		color: var(--muted);
		font-size: 12px;
		line-height: 1.35;
	}
	.label {
		font-size: 13px;
		font-weight: 600;
		margin-bottom: 6px;
	}
	.aspects {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 6px;
		margin-bottom: 6px;
	}
	.aspect {
		text-align: left;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		padding: 7px 9px;
		border-radius: 8px;
		border: 1px solid var(--line);
	}
	.aspect.on {
		border-color: var(--beak);
		background: rgba(255, 138, 31, 0.14);
	}
	.switch {
		width: 38px;
		height: 22px;
		border-radius: 99px;
		background: var(--line);
		position: relative;
		transition: background 0.15s;
		flex: none;
	}
	.switch::after {
		content: '';
		position: absolute;
		top: 3px;
		left: 3px;
		width: 16px;
		height: 16px;
		border-radius: 50%;
		background: #fff;
		transition: transform 0.15s;
	}
	.switch.on {
		background: var(--beak);
	}
	.switch.on::after {
		transform: translateX(16px);
	}
	.seg {
		display: grid;
		grid-template-columns: 1fr 1fr;
		border: 1px solid var(--line);
		border-radius: 9px;
		overflow: hidden;
	}
	.seg button {
		padding: 8px;
		font-size: 13px;
	}
	.seg button.on {
		background: var(--card);
		color: var(--beak-2);
	}
	.verdict {
		font-size: 13.5px;
		margin: 0;
	}
	.small {
		font-size: 12.5px;
	}
</style>
