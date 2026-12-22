import type { Config, CropConfig } from './api';

export type RetouchInfo = { id: string; label: string; text: string; group: 'People' | 'Scene' | 'Lens' };

/** Every retouch, in the order the Retouch screen shows them. */
export const RETOUCH: RetouchInfo[] = [
	{ id: 'skin', group: 'People', label: 'Smooth skin', text: 'Softens skin texture on faces without blurring eyes or hair.' },
	{ id: 'bodyskin', group: 'People', label: 'Smooth body skin', text: 'The same, gentler, on arms, shoulders and backs.' },
	{ id: 'teeth', group: 'People', label: 'Whiten teeth', text: 'Brightens teeth and takes out yellow.' },
	{ id: 'eyes', group: 'People', label: 'Brighten eyes', text: 'Adds clarity and light to the whites and irises.' },
	{ id: 'lips', group: 'People', label: 'Enhance lips', text: 'A touch more color, a little smoother.' },
	{ id: 'eyebrows', group: 'People', label: 'Define eyebrows', text: 'Darkens and sharpens brows slightly.' },
	{ id: 'hair', group: 'People', label: 'Smooth hair', text: 'Calms frizz and flyaways by softening hair texture.' },
	{ id: 'subject', group: 'Scene', label: 'Brighten subject', text: 'Lifts the people in the frame a little so they stand out.' },
	{ id: 'background', group: 'Scene', label: 'Darken background', text: 'Pulls the background down slightly to match.' },
	{ id: 'sky', group: 'Scene', label: 'Deepen sky', text: 'Brings back highlight detail and color in skies.' },
	{
		id: 'lens',
		group: 'Lens',
		label: 'Lens corrections',
		text: "Turns on Lightroom's lens profile and removes color fringing. No mask needed."
	}
];

export const RETOUCH_LABELS: Record<string, string> = Object.fromEntries(RETOUCH.map((r) => [r.id, r.label]));

export const ASPECTS: { id: string; label: string; text: string }[] = [
	{ id: 'original', label: 'Original', text: 'Keep the frame' },
	{ id: '4:5', label: '4:5', text: '8×10, Instagram' },
	{ id: '5:7', label: '5:7', text: 'Print' },
	{ id: '1:1', label: '1:1', text: 'Square' },
	{ id: '16:9', label: '16:9', text: 'Widescreen' }
];

export const NO_CROP: CropConfig = { straighten: false, aspect: 'original', follow_subject: true };

export function cropSummary(c: CropConfig | undefined): string {
	if (!c) return 'None';
	const parts: string[] = [];
	if (c.straighten) parts.push('Straighten');
	if (c.aspect !== 'original') parts.push(`${c.aspect}${c.follow_subject ? ', follows people' : ''}`);
	return parts.length ? parts.join(' · ') : 'None';
}

export function retouchSummary(config: Config): string {
	const n = config.retouch.length;
	return n ? `${n} retouch${n === 1 ? '' : 'es'}` : 'None';
}
