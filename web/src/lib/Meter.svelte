<script lang="ts">
	import { meterPos, tooLoud } from './fader.ts'

	/** `db`: the signal, 0 = full scale. `flat`: lying, loud is on the right. */
	let { db, flat = false }: { db: number; flat?: boolean } = $props()
	const rest = $derived(1 - meterPos(db))
</script>

<!-- The colors stand still, a cover slides over them. -->
<div class={['meter', { flat, loud: tooLoud(db) }]} aria-hidden="true">
	<div class="cover" style:background-size={flat ? `${rest * 100}% 100%` : `100% ${rest * 100}%`}></div>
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
		/* One pixel short, or the red shines through at the edge of the cover. */
		background: linear-gradient(to right, #35c26b 0 80%, #f2c230 80% 95%, #ff5247 95%) left / calc(100% - 1px) 100% no-repeat #0c0f12;
	}
	.loud {
		background: #ff5247;
	}
	.cover {
		position: absolute;
		inset: 0;
		/* Not a transform: Safari makes and drops a layer for each transition of one, and a layer that
		   changes next to the row of strips ends a swipe under the finger. This is only painted. */
		background: linear-gradient(#0c0f12, #0c0f12) top / 100% 100% no-repeat;
		transition: background-size 0.12s linear;
	}
	.flat .cover {
		background-position: right;
	}
</style>
