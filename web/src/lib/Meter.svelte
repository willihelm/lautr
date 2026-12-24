<script lang="ts">
	import { meterPos, tooLoud } from './fader.ts'

	/** `db`: the signal, 0 = full scale. `flat`: lying, loud is on the right. */
	let { db, flat = false }: { db: number; flat?: boolean } = $props()
	const rest = $derived(1 - meterPos(db))
</script>

<!-- The colors stand still, a cover slides over them. -->
<div class={['meter', { flat, loud: tooLoud(db) }]} aria-hidden="true">
	<div class="cover" style:transform="{flat ? 'scaleX' : 'scaleY'}({rest})"></div>
</div>

<style>
	.meter {
		position: relative;
		width: 100%;
		height: 100%;
		overflow: hidden;
		border-radius: 3px;
		/* -12 dB and -3 dB */
		background: linear-gradient(to top, #35c26b 0 80%, #f2c230 80% 95%, #ff5247 95%);
		pointer-events: none;
	}
	.flat {
		background: linear-gradient(to right, #35c26b 0 80%, #f2c230 80% 95%, #ff5247 95%);
	}
	.loud {
		background: #ff5247;
	}
	.cover {
		position: absolute;
		inset: 0;
		background: #0c0f12;
		transform-origin: top;
		transition: transform 0.12s linear;
	}
	.flat .cover {
		transform-origin: right;
	}
</style>
