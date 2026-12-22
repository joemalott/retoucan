<script lang="ts">
	import type { Config, StyleSummary } from '$lib/api';
	import { RETOUCH } from '$lib/options';

	let { config, styles, save }: { config: Config; styles: StyleSummary[]; save: (c: Config) => Promise<void> } =
		$props();

	const GROUPS = ['People', 'Scene', 'Lens'] as const;
	const GROUP_TEXT: Record<string, string> = {
		People: 'Found by Lightroom on every face and person.',
		Scene: 'Subject, background and sky.',
		Lens: 'Plain settings, applied to every photo.'
	};

	let style = $derived(styles.find((s) => s.id === config.style) ?? styles[0]);

	function toggle(id: string) {
		const on = config.retouch.includes(id);
		save({ ...config, retouch: on ? config.retouch.filter((r) => r !== id) : [...config.retouch, id] });
	}
</script>

<div class="page">
	<header>
		<h2>Retouch</h2>
		<p class="muted">
			Lightroom finds faces, teeth, eyes, skies and subjects with its own AI masks. Retoucan adds the masks; you can tweak
			or delete any of them in Lightroom's Masking panel.
		</p>
	</header>
	{#each GROUPS as g}
		{@const items = RETOUCH.filter((o) => o.group === g)}
		{@const count = items.filter((o) => config.retouch.includes(o.id)).length}
		<section>
			<div class="ghead">
				<h3>{g}</h3>
				<span class="muted small">{GROUP_TEXT[g]}</span>
				<span class="count">{count} of {items.length} on</span>
			</div>
			<div class="grid">
				{#each items as o}
					{@const on = config.retouch.includes(o.id)}
					{@const learned = style?.retouch_learned.includes(o.id)}
					<button class="card opt" class:on onclick={() => toggle(o.id)}>
						<div class="top">
							<h3>{o.label}</h3>
							<span class="switch" class:on></span>
						</div>
						<p class="muted">{o.text}</p>
						{#if learned}
							<span class="pill learned">Uses the amounts from “{style.name}”</span>
						{/if}
					</button>
				{/each}
			</div>
		</section>
	{/each}
	<p class="muted small">
		Changes to retouch amounts reach Lightroom the next time it starts.
	</p>
</div>

<style>
	.page {
		padding: 28px 32px;
		display: flex;
		flex-direction: column;
		gap: 20px;
	}
	header h2 {
		font-size: 26px;
		margin-bottom: 4px;
	}
	header p {
		max-width: 680px;
	}
	section {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}
	.ghead {
		display: flex;
		align-items: baseline;
		gap: 12px;
	}
	.ghead h3 {
		font-size: 15px;
	}
	.count {
		margin-left: auto;
		font-size: 12.5px;
		color: var(--beak-2);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: 14px;
	}
	.opt {
		text-align: left;
		display: flex;
		flex-direction: column;
		gap: 8px;
		transition: border-color 0.15s;
	}
	.opt.on {
		border-color: var(--beak);
	}
	.top {
		display: flex;
		justify-content: space-between;
		align-items: center;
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
	.learned {
		align-self: flex-start;
		color: var(--beak-2);
	}
	.small {
		font-size: 13px;
	}
</style>
