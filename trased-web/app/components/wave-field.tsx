import { useEffect, useRef, type CSSProperties } from "react";

/**
 * The dot field: a grid of points seen in perspective, riding three summed
 * waves. `phase` offsets it in time so two fields on a page don't move as one;
 * `horizonAt` is where the far edge sits, as a fraction of the height.
 */
export default function WaveField({ phase, horizonAt, style }: { phase: number; horizonAt: number; style?: CSSProperties }) {
	const ref = useRef<HTMLCanvasElement>(null);

	useEffect(() => {
		const cv = ref.current;
		if (!cv) return;
		const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
		let t = 0;
		let raf = 0;

		const draw = () => {
			const dpr = Math.min(window.devicePixelRatio || 1, 2);
			const W = cv.clientWidth;
			const H = cv.clientHeight;
			if (!W || !H) return;
			if (cv.width !== Math.round(W * dpr)) {
				cv.width = Math.round(W * dpr);
				cv.height = Math.round(H * dpr);
			}
			const g = cv.getContext("2d");
			if (!g) return;
			g.setTransform(dpr, 0, 0, dpr, 0, 0);
			g.clearRect(0, 0, W, H);
			const tt = t + phase;
			const rows = 46;
			const cols = 150;
			const horizon = H * horizonAt;
			for (let r = 0; r < rows; r++) {
				const z = r / (rows - 1);
				const zz = 1 + z * 5;
				for (let c = 0; c < cols; c++) {
					const x = (c / (cols - 1)) * 2 - 1;
					const wave =
						Math.sin(x * 3.1 + tt * 2 + z * 2.4) * 0.5 +
						Math.sin(x * 7.3 - tt * 1.3 + z * 5) * 0.18 +
						Math.cos(z * 6 - tt) * 0.25;
					const sx = W / 2 + (x * W * 1.15) / zz;
					const sy = horizon + (H * 0.78) / zz - (wave * (H * 0.22)) / zz;
					if (sx < -4 || sx > W + 4) continue;
					// A fixed pseudo-random per dot: a few are brighter and larger.
					const h = Math.sin(r * 12.9898 + c * 78.233) * 43758.5453;
					const n = h - Math.floor(h);
					const a = Math.max(0, (1 - z) * 0.85 + 0.08) * (n > 0.97 ? 1.6 : 0.75);
					const s = (n > 0.97 ? 1.8 : 1.1) * (1.25 - z * 0.6);
					g.fillStyle = `rgba(255,255,255,${Math.min(1, a).toFixed(3)})`;
					g.fillRect(sx, sy, s, s);
				}
			}
		};

		const tick = () => {
			draw();
			t += 0.006;
			raf = requestAnimationFrame(tick);
		};

		if (reduce) {
			draw();
			window.addEventListener("resize", draw);
			return () => window.removeEventListener("resize", draw);
		}
		tick();
		return () => cancelAnimationFrame(raf);
	}, [phase, horizonAt]);

	return <canvas ref={ref} aria-hidden="true" style={style} />;
}
