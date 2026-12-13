import { useEffect, useRef, useState, type CSSProperties } from "react";

/**
 * The product film. Silent and looping; it loads and plays only once it is on
 * screen, and pauses when scrolled away. With reduced motion it waits for a
 * click instead, behind the browser's own controls.
 */
export default function DemoVideo({ src, poster, style }: { src: string; poster: string; style?: CSSProperties }) {
	const ref = useRef<HTMLVideoElement>(null);
	const [manual, setManual] = useState(false);

	useEffect(() => {
		const video = ref.current;
		if (!video) return;
		if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
			setManual(true);
			return;
		}
		const seen = new IntersectionObserver(
			([entry]) => {
				if (entry.isIntersecting) video.play().catch(() => setManual(true));
				else video.pause();
			},
			{ threshold: 0.35 }
		);
		seen.observe(video);
		return () => seen.disconnect();
	}, []);

	return (
		<video
			ref={ref}
			src={src}
			poster={poster}
			muted
			loop
			playsInline
			preload="none"
			controls={manual}
			aria-label="An agent asks Trased for a churn report: Trased signs in to the app, opens the report, exports it, and hands back a screenshot, Markdown, HTML and a CSV."
			style={style}
		/>
	);
}
