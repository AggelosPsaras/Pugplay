import { useEffect, useRef, useState } from "react";
import type { PageProps } from "../../src/plugins";

// Kept while the window is open, so scrolling back doesn't ask League again.
const known = new Map<string, string>();
const queue: (() => Promise<void>)[] = [];
let busy = 0;

/** A few at a time, so League and PugPlay stay quick. */
function next() {
  while (busy < 4 && queue.length) {
    busy++;
    queue.shift()!().finally(() => {
      busy--;
      next();
    });
  }
}

/** One of League's own pictures, once it has been scrolled to. */
export function Picture({ path, call }: { path: string; call: PageProps["call"] }) {
  const place = useRef<HTMLSpanElement>(null);
  const [, done] = useState("");
  const url = known.get(path);
  useEffect(() => {
    if (known.has(path) || !path) return;
    let wanted = false;
    const job = async () => {
      if (!wanted) return;
      // Without a picture the name is still there.
      if (!known.has(path)) await call<string>("picture", path).then((u) => void known.set(path, u), () => {});
      done(path);
    };
    const o = new IntersectionObserver(([e]) => {
      if (e.isIntersecting === wanted) return;
      wanted = e.isIntersecting;
      if (wanted) {
        queue.push(job);
        next();
      }
    }, { rootMargin: "200px" });
    o.observe(place.current!);
    return () => {
      wanted = false;
      o.disconnect();
    };
  }, [path, call]);
  return <span ref={place}>{url && <img src={url} alt="" draggable={false} />}</span>;
}
