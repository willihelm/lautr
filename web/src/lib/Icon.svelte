<script lang="ts" module>
	/** Line icons on a 24 grid, drawn with the stroke of the text around them. */
	const PATHS = {
		lock: 'M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 017 0v3',
		unlock: 'M6 11h12v9H6zM8.500 11V7a3.500 3.500 0 016.800-1.200',
		headphones: 'M4 14v-2a8 8 0 0116 0v2M4 14h3v6H4zM17 14h3v6h-3z',
		person: 'M12 12a4 4 0 100-8 4 4 0 000 8M4.500 21a7.500 7.500 0 0115 0',
		hide: 'M3 3l18 18M10.600 6.100A9 9 0 0112 6c5 0 9 6 9 6a16 16 0 01-2.600 3.100M6.400 7.600C4.300 9.100 3 12 3 12s4 6 9 6a8.600 8.600 0 004-1M9.900 10a3 3 0 004.100 4.200',
		home: 'M8 3h8a2 2 0 012 2v14a2 2 0 01-2 2H8a2 2 0 01-2-2V5a2 2 0 012-2M12 8.500v7M8.500 12h7',
		help: 'M12 21a9 9 0 100-18 9 9 0 000 18M9.500 9.500a2.500 2.500 0 114 2c-1 .700-1.500 1.200-1.500 2.500M12 17h.010',
		layers: 'M12 3l9 5-9 5-9-5zM3 13l9 5 9-5',
		plus: 'M12 5v14M5 12h14',
		back: 'M14 5l-7 7 7 7',
		next: 'M9 5l7 7-7 7',
		sound: 'M4 9v6h4l5 4V5L8 9zM16.500 9a4 4 0 010 6',
		muted: 'M4 9v6h4l5 4V5L8 9zM16.500 9.500l5 5m0-5l-5 5',
		star: 'M12 3.500l2.600 5.300 5.900.900-4.300 4.100 1 5.800-5.200-2.700-5.200 2.700 1-5.800-4.300-4.100 5.900-.900z',
		front: 'M12 20V5M6 11l6-6 6 6',
		center: 'M12 4v16M8 8l-4 4 4 4M16 8l4 4-4 4',
		copy: 'M9 9h11v11H9zM15 9V4H4v11h5',
		update: 'M12 4v11M7 10.500l5 5 5-5M5 20h14',
		undo: 'M9 14L4 9l5-5M4 9h10a6 6 0 010 12h-3',
		edit: 'M4 20h4L19 9l-4-4L4 16zM13 7l4 4',
		reset: 'M4 12a8 8 0 108-8 8 8 0 00-6 2.700M4 3v4h4',
		redo: 'M15 14l5-5-5-5M20 9H10a6 6 0 000 12h3',
		history: 'M4 12a8 8 0 108-8 8 8 0 00-6 2.700M4 3v4h4M12 8v4.500l3 2',
		build: 'M4 20h16M4 20v-5h5v5M9 20V10h5v10M14 20V4h5v16',
		minus: 'M5 12h14',
		qr: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2v2M20 14v2M14 20h2M20 20h.010M17 17.500h.010',
		dots: 'M5.500 12h.010M12 12h.010M18.500 12h.010',
		gear: 'M12 18.500a6.500 6.500 0 100-13 6.500 6.500 0 000 13M12 14.500a2.500 2.500 0 100-5 2.500 2.500 0 000 5M12 2.500v3M12 18.500v3M2.500 12h3M18.500 12h3M5.300 5.300l2.100 2.100M16.600 16.600l2.100 2.100M5.300 18.700l2.100-2.100M16.600 7.400l2.100-2.100',
		tools: 'M14.500 6.500a4 4 0 00-5.400 5L4 16.600V20h3.400l5.100-5.100a4 4 0 005-5.400l-2.500 2.500-2.500-.500-.500-2.500z',
	} as const
	export type IconName = keyof typeof PATHS
</script>

<script lang="ts">
	let { name, filled = false, size = 24 }: { name: IconName; filled?: boolean; size?: number } = $props()
</script>

<svg class={['icon', { filled }]} viewBox="0 0 24 24" width={size} height={size} aria-hidden="true"><path d={PATHS[name]} /></svg>

<style>
	.icon {
		flex: none;
		display: block;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.filled {
		fill: currentColor;
	}
</style>
